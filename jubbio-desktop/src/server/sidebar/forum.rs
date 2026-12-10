use super::*;
use crate::rest::forum::{self, SubscribedForumThread};
use crate::rest::types::forum::ItemPostStatus;

use crate::permissions::MANAGE_THREADS;

impl HomeView {
    fn sidebar_subscribed(&self, channel: &str) -> &[SubscribedForumThread] {
        match self.stores.sidebar_forum_subscriptions.get(channel) {
            Some(Fetch::Ready(threads)) => threads,
            _ => &[],
        }
    }

    fn sidebar_thread_unread(&self, thread: &SubscribedForumThread) -> bool {
        let read = self.unread.channel(&thread.thread_channel_id);
        read.unread > 0 || read.mentions > 0 || !self.unread.has_state(&thread.thread_channel_id) && thread.has_unread
    }

    pub(super) fn sidebar_thread_reads<'a>(&'a self, channel: &str) -> impl Iterator<Item = &'a str> + 'a {
        self.forum_unread.of_forum(channel)
            .map(|(id, _)| id.as_str())
            .filter(|id| {
                let read = self.unread.channel(id);
                read.unread > 0 || read.mentions > 0
            })
    }

    pub(super) fn sidebar_read_ids(&self, channel: &str) -> Vec<String> {
        let read = self.unread.channel(channel);
        let parent = (read.unread > 0 || read.mentions > 0).then(|| channel.to_owned());
        parent
            .into_iter()
            .chain(self.sidebar_thread_reads(channel).map(str::to_owned))
            .collect()
    }

    pub(in crate::server) fn sidebar_mentions(&self, channel: &str) -> u64 {
        self.forum_unread.of_forum(channel)
            .fold(self.unread.channel(channel).mentions, |total, (thread, _)| {
                total.saturating_add(self.unread.channel(thread).mentions)
            })
    }

    pub(crate) fn invalidate_sidebar_forum(&mut self, channel: &str) {
        if self.stores.sidebar_forum_subscriptions.remove(channel).is_some() {
            if let Some(state) = self.server.as_mut() { state.sidebar_layout = None; }
        }
    }

    pub(super) fn sidebar_forum_threads(
        &mut self,
        guild: &str,
        channel: &str,
        active: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.stores.sidebar_forum_subscriptions.contains_key(channel) {
            self.stores
                .sidebar_forum_subscriptions
                .insert(channel.to_owned(), Fetch::Loading);
            let key = channel.to_owned();
            let target = key.clone();
            let guild = guild.to_owned();
            let response_guild = guild.clone();
            self.run_in_background(
                move |api| forum::get_subscribed_posts(&api, &guild, &target),
                move |this, result, cx| {
                    if matches!(this.stores.sidebar_forum_subscriptions.get(&key), Some(Fetch::Loading)) {
                        if let Ok(rows) = &result {
                            for thread in rows {
                                this.forum_unread.register(
                                    &thread.thread_channel_id,
                                    crate::forum_unread::Topic { guild: response_guild.clone(), forum: key.clone(), post: thread.post_id.clone(), name: thread.name.clone(), last_read: None },
                                );
                            }
                            for thread in rows.iter().filter(|thread| thread.has_unread) {
                                this.unread
                                    .seed_thread_unread(&thread.thread_channel_id, &response_guild);
                            }
                        }
                        this.stores.sidebar_forum_subscriptions.insert(
                            key,
                            match result {
                                Ok(rows) => Fetch::Ready(rows),
                                Err(error) => Fetch::Failed(error.message),
                            },
                        );
                        if let Some(state) = this.server.as_mut() { state.sidebar_layout = None; }
                        cx.notify();
                    }
                },
                cx,
            );
        }
        let threads: Vec<_> = self
            .sidebar_subscribed(channel)
            .iter()
            .filter(|thread| !thread.is_archived || active == Some(thread.thread_channel_id.as_str()))
            .cloned()
            .collect();
        if threads.is_empty() {
            return None;
        }
        let last = threads.len() - 1;
        let branch = alpha(crate::theme::tw::white(), 0.1);
        let mut rows = div().ml(px(24.0)).py(px(2.0)).flex().flex_col();
        for (index, thread) in threads.into_iter().enumerate() {
            let is_active = active == Some(thread.thread_channel_id.as_str());
            let unread = self.sidebar_thread_unread(&thread);
            let topic_badge = self.forum_topic_badge(&thread.thread_channel_id, cx);
            let channel_id = channel.to_owned();
            let menu_channel = channel.to_owned();
            let post = thread.post_id.clone();
            let menu_post = post.clone();
            rows = rows.child(
                div()
                    .id(SharedString::from(format!("forum-thread-{}", thread.thread_channel_id)))
                    .flex()
                    .items_center()
                    .h(px(30.0))
                    .gap(px(2.0))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            let entries = this.sidebar_thread_entries(&menu_post);
                            this.show_menu(
                                crate::menus::Owner::SidebarForumThread(menu_channel.clone(), menu_post.clone()),
                                entries,
                                vec![],
                                e.position,
                                window,
                                cx,
                            );
                        }),
                    )
                    .child(
                        div()
                            .relative()
                            .w(px(20.0))
                            .h_full()
                            .flex_none()
                            .child(
                                div()
                                    .absolute()
                                    .left(px(9.0))
                                    .top_0()
                                    .w(px(1.5))
                                    .h(px(if index == last { 16.0 } else { 30.0 }))
                                    .bg(branch),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .left(px(9.0))
                                    .top(px(15.0))
                                    .w(px(10.0))
                                    .h(px(1.5))
                                    .bg(branch),
                            ),
                    )
                    .child(
                        div()
                            .id("open")
                            .flex_1()
                            .min_w_0()
                            .rounded(px(6.0))
                            .px(px(8.0))
                            .py(px(4.0))
                            .truncate()
                            .text_xs()
                            .cursor_pointer()
                            .font_weight(if is_active || unread {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::MEDIUM
                            })
                            .text_color(if is_active || unread {
                                Theme::text_primary()
                            } else {
                                Theme::text_muted()
                            })
                            .when(is_active, |el| el.bg(Theme::interactive_active()))
                            .when(!is_active, |el| el.hover(|s| s.bg(alpha(Theme::surface_inset(), 0.4))))
                            .child(thread.name.clone())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open_sidebar_thread(channel_id.clone(), post.clone(), cx)
                            })),
                    )
                    .children(topic_badge),
            );
        }
        Some(rows.into_any_element())
    }

    pub(crate) fn open_sidebar_thread(&mut self, channel: String, post_id: String, cx: &mut Context<Self>) {
        self.open_forum_topic_with_layout(channel, post_id, None, true, cx);
    }

    pub(crate) fn open_forum_topic(&mut self, channel: String, post_id: String, jump: Option<(String, String)>, cx: &mut Context<Self>) {
        self.open_forum_topic_with_layout(channel, post_id, jump, false, cx);
    }

    fn open_forum_topic_with_layout(&mut self, channel: String, post_id: String, jump: Option<(String, String)>, expanded: bool, cx: &mut Context<Self>) {
        self.nav.message_request = None;
        let Some(guild) = self.channel_sidebar_guild() else { return };
        if let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) {
            forum.pending_sidebar_post = None;
        }
        let same_forum = self
            .server
            .as_ref()
            .and_then(|state| state.forum.as_ref())
            .is_some_and(|forum| forum.channel == channel);
        if same_forum {
            if let Some(post) = self.forum_find_post(&post_id) {
                self.finish_forum_topic(post, jump, expanded, cx);
                return;
            }
        } else if expanded {
            self.open_forum_channel(channel.clone(), cx);
        } else {
            self.open_forum_channel_by_user(channel.clone(), cx);
        }
        let Some(forum) = self.server.as_mut().and_then(|state| state.forum.as_mut()) else { return };
        let request = crate::navigation::next_request_epoch();
        forum.pending_sidebar_post = Some(request);
        let requested_post = post_id.clone();
        let target = channel.clone();
        let target_guild = guild.clone();
        self.run_in_background(
            move |api| forum::get_forum_post(&api, &target_guild, &target, &post_id),
            move |this, result, cx| {
                if this.channel_sidebar_guild().as_deref() != Some(guild.as_str()) { return; }
                let Some(forum) = this.server.as_mut().and_then(|state| state.forum.as_mut())
                    .filter(|forum| forum.channel == channel && forum.pending_sidebar_post == Some(request)) else { return };
                forum.pending_sidebar_post = None;
                match result {
                    Ok(post) if post.id == requested_post && post.channel_id == channel && post.guild_id == guild =>
                        this.finish_forum_topic(post, jump, expanded, cx),
                    Ok(_) => this.message_destination_error(None, cx),
                    Err(error) => this.message_destination_error(Some(&error), cx),
                }
            },
            cx,
        );
    }

    fn finish_forum_topic(&mut self, post: crate::rest::types::forum::ForumPost, jump: Option<(String, String)>, expanded: bool, cx: &mut Context<Self>) {
        let thread = if post.thread_channel_id.is_empty() { &post.id } else { &post.thread_channel_id };
        if jump.as_ref().is_some_and(|(channel, _)| channel != thread) {
            self.message_destination_error(None, cx);
            return;
        }
        if self.open_scope().is_none_or(|(_, channel)| channel != *thread) {
            self.nav.jump_on_open = jump.clone();
            self.open_forum_post(post, cx);
            self.nav.jump_on_open = None;
        }
        if expanded {
            self.expand_forum_post(cx);
        }
        if let Some((channel, message)) = jump {
            if self.open_scope().is_some_and(|(_, open)| open == channel) {
                self.jump_to_message(message, cx);
            }
        }
    }

    fn sidebar_thread_entries(&self, post_id: &str) -> Vec<MenuEntry> {
        let mut entries =
            vec![MenuEntry::item("unsubscribe", tr("forum.unsubscribe")).icon("icons/solar-bell-off-bold-duotone.svg")];
        let post = self.forum_find_post(post_id);
        let moderator = self
            .channel_sidebar_guild()
            .is_some_and(|guild| self.resolved_guild_access(&guild).has(MANAGE_THREADS));
        let author = post
            .as_ref()
            .is_some_and(|post| self.data().is_some_and(|data| data.me.id == post.author_id));
        if moderator {
            entries.extend([
                MenuEntry::separator(),
                MenuEntry::item(
                    "pin",
                    tr(if post.as_ref().is_some_and(|post| post.is_pinned) {
                        "forum.unpin"
                    } else {
                        "forum.pin"
                    }),
                )
                .icon("icons/solar-pin-bold-duotone.svg"),
                MenuEntry::item(
                    "lock",
                    tr(if post.as_ref().is_some_and(|post| post.is_locked) {
                        "forum.unlock"
                    } else {
                        "forum.lock"
                    }),
                )
                .icon("icons/solar-lock-bold-duotone.svg"),
                MenuEntry::separator(),
                MenuEntry::item("open", tr("forum.status.open")).icon("icons/solar-check-circle-bold-duotone.svg").icon_color(crate::theme::tw::green_400()),
                MenuEntry::item("closed", tr("forum.status.closed")).icon("icons/solar-close-circle-bold-duotone.svg").icon_color(crate::theme::tw::red_400()),
                MenuEntry::item("resolved", tr("forum.status.resolved")).icon("icons/solar-check-circle-bold-duotone.svg").icon_color(crate::theme::tw::blue_400()),
                MenuEntry::separator(),
                MenuEntry::item("archive", tr("forum.archive")).icon("icons/lucide-archive.svg").icon_color(crate::theme::tw::amber_400()),
            ]);
        }
        if moderator || author {
            entries.extend([
                MenuEntry::separator(),
                MenuEntry::item("delete", tr("common.delete"))
                    .icon(DELETE)
                    .destructive()
                    .keep_open(),
            ]);
        }
        if self.message_developer_mode() {
            entries.extend([
                MenuEntry::separator(),
                MenuEntry::item("copy-id", tr("forum.copyPostId")).icon(COPY),
            ]);
        }
        entries
    }

    pub(crate) fn sidebar_forum_picked(
        &mut self,
        channel: String,
        post_id: String,
        action: &str,
        menu: &Entity<crate::ui::Menu>,
        cx: &mut Context<Self>,
    ) {
        let Some(guild) = self.channel_sidebar_guild() else {
            return;
        };
        let post = self.forum_find_post(&post_id);
        let moderator = self.resolved_guild_access(&guild).has(MANAGE_THREADS);
        let author = post
            .as_ref()
            .is_some_and(|post| self.data().is_some_and(|data| data.me.id == post.author_id));
        match action {
            "copy-id" if self.message_developer_mode() => {
                cx.write_to_clipboard(ClipboardItem::new_string(post_id));
                return;
            }
            "delete" if moderator || author => {
                menu.update(cx, |menu, cx| {
                    menu.set_entries(
                        vec![
                            MenuEntry::item("confirm-delete", tr("forum.deletePost"))
                                .icon(DELETE)
                                .destructive()
                                .description(tr("forum.deletePostDesc")),
                            MenuEntry::item("cancel", tr("common.cancel")),
                        ],
                        cx,
                    )
                });
                return;
            }
            "unsubscribe" => {}
            "confirm-delete" if moderator || author => {}
            "pin" | "lock" | "open" | "closed" | "resolved" | "archive" if moderator => {}
            _ => return,
        }
        let action = action.to_owned();
        let request_channel = channel.clone();
        self.run_in_background(
            move |api| {
                let g = &guild;
                let c = &request_channel;
                let p = &post_id;
                match action.as_str() {
                    "unsubscribe" => forum::unsubscribe_from_post(&api, g, c, p),
                    "confirm-delete" => forum::delete_forum_post(&api, g, c, p),
                    "pin" => forum::update_post_pin(&api, g, c, p, !post.as_ref().is_some_and(|post| post.is_pinned)),
                    "lock" => forum::update_post_lock(&api, g, c, p, !post.as_ref().is_some_and(|post| post.is_locked)),
                    "archive" => forum::set_post_archived(&api, g, c, p, true),
                    "open" => forum::update_post_status(&api, g, c, p, &ItemPostStatus::Open),
                    "closed" => forum::update_post_status(&api, g, c, p, &ItemPostStatus::Closed),
                    "resolved" => forum::update_post_status(&api, g, c, p, &ItemPostStatus::Resolved),
                    _ => Ok(()),
                }
            },
            move |this, result, cx| {
                if result.is_ok() {
                    this.invalidate_sidebar_forum(&channel);
                    cx.notify();
                }
            },
            cx,
        );
    }
}
