//! Offline-only gallery fixture. Called after bench_start("chat-history").
//! It must never navigate, attach a gateway, or submit a real request.
use super::*;
use crate::{app_api::UserMeta, home::Fetch};
use serde_json::json;

impl HomeView {
    pub(crate) fn seed_message_thread_preview(&mut self, joined: bool, status: &str, cx: &mut Context<Self>) {
        let Some((Some(guild), parent)) = self.open_scope() else {
            return;
        };
        if guild != "qa-guild" || parent != "qa-lobby" {
            return;
        }
        // An ordinary member can reply to an open thread. A thread author
        // may edit its title without the moderator's lock bypass.
        if matches!(status, "member" | "locked" | "closed") {
            use crate::chat::message_policy::{ADD_REACTIONS, READ_MESSAGE_HISTORY, SEND_MESSAGES, VIEW_CHANNEL};
            const SEND_MESSAGES_IN_THREADS: u64 = 1 << 48;
            if let Some(summary) = self.data_mut().and_then(|d| d.guilds.iter_mut().find(|g| g.id == guild)) {
                summary.is_owner = Some(false);
            }
            if let Some(Fetch::Ready(groups)) = self.server.as_mut().map(|server| &mut server.channels) {
                if let Some(room) = groups.iter_mut().flat_map(|g| &mut g.channels).find(|ch| ch.id == parent) {
                    room.effective_permissions = Some(
                        VIEW_CHANNEL | READ_MESSAGE_HISTORY | SEND_MESSAGES | SEND_MESSAGES_IN_THREADS | ADD_REACTIONS,
                    );
                }
            }
            self.cache_message_permissions();
        }
        let source = "495".to_owned();
        let child = "81273454733".to_owned();
        let title = "Hafta sonu buluşması";
        let excerpt = "**Cumartesi** için <@102> ve <@&47> ile <#48> kanalında buluşalım mı?";
        let scope = (guild.clone(), parent.clone(), source.clone());
        let author = |id: i64, name: &str| UserMeta {
            id,
            username: format!("user_{id}"),
            display_name: Some(name.into()),
            ..Default::default()
        };
        let row = |id: u64, user: i64, name: &str, body: &str, channel: &str| Message {
            id: id.to_string(),
            author_id: user.to_string(),
            author: Some(author(user, name)),
            channel_id: channel.to_owned(),
            guild_id: guild.clone(),
            content: body.into(),
            message_type: "default".into(),
            created_at: format!("2026-12-12T12:{:02}:00Z", id % 60),
            ..Default::default()
        };
        let mut opening = row(495, 101, "Ada", excerpt, &parent);
        opening.mentions = json!({
            "users":[{"id":"102", "username":"deniz_t", "display_name":"Deniz"}],
            "roles":[{"id":"47", "name":"Tasarım"}],
            "channels":[{"id":"48","name":"buluşma"}]
        });
        if let Some(server) = self.server.as_mut() {
            let primary = vec![
                row(492, 103, "Ece", "Sunumların son hâli hazır.", &parent),
                row(493, 102, "Deniz", "Hafta sonu birlikte gözden geçirelim mi?", &parent),
                row(494, 104, "Emre", "Cumartesi öğleden sonra uygunum.", &parent),
                opening,
                row(496, 103, "Ece", "Ben de gelirim.", &parent),
                row(497, 104, "Emre", "Saati Thread içinde netleştirelim.", &parent),
            ];
            server.messages = Fetch::Ready(primary.into());
            server.pagination.has_more = false;
            server.pagination.loading_older = false;
        }
        self.sync_drafts(cx);
        // Give the gallery a rendered parent before exercising both transitions.
        #[cfg(test)]
        if status == "motion" {
            cx.spawn(async move |view, cx| {
                use std::time::Duration;
                cx.background_executor().timer(Duration::from_secs(3)).await;
                let _ = view.update(cx, |view, cx| view.seed_message_thread_preview(true, "open", cx));
                cx.background_executor().timer(Duration::from_millis(1400)).await;
                let _ = view.update(cx, |view, cx| view.dismiss_thread_panel(cx));
            }).detach();
            return;
        }
        let active = !matches!(status, "new" | "denied" | "failed" | "asking");
        let post = active.then(|| ForumPost {
            id: "811111111".into(),
            channel_id: parent.clone(),
            thread_channel_id: child.clone(),
            guild_id: guild.clone(),
            title: title.into(),
            author: Some(crate::rest::types::forum::ForumAuthor {
                id: 101,
                username: "ada".into(),
                display_name: "Ada".into(),
                avatar_url: String::new(),
            }),
            author_id: 101,
            content: String::new(),
            status: if status == "closed" {
                ItemPostStatus::Closed
            } else {
                ItemPostStatus::Open
            },
            is_pinned: false,
            is_locked: status == "locked",
            is_private: false,
            is_answered: false,
            is_archived: false,
            archived_at: None,
            answer_message_id: None,
            upvote_count: 0,
            downvote_count: 0,
            score: 0,
            reply_count: 3,
            view_count: 3,
            thumbnail_url: String::new(),
            user_vote: None,
            is_subscribed: joined,
            tags: vec![],
            last_activity_at: "2026-12-12T12:30:00Z".into(),
            created_at: "2026-12-12T12:22:00Z".into(),
            updated_at: "2026-12-12T12:30:00Z".into(),
        });
        let data = (!matches!(status, "failed" | "asking")).then(|| ThreadMetadata {
            kind: "thread".into(),
            id: active.then(|| child.clone()),
            source_message_id: source,
            guild_id: guild.clone(),
            parent_id: parent.clone(),
            excerpt: if status == "loading" { String::new() } else { excerpt.into() },
            can_create: status == "new",
            can_reply: matches!(status, "open" | "member" | "loading"),
            can_manage: active && status != "loading" && status != "member",
            can_join: active && status != "loading" && status != "closed",
            is_joined: joined,
            post: post.clone(),
        });
        self.start_thread_panel(scope, data, cx);
        if active {
            self.park_channel(child.clone(), cx);
        }
        let mut binding = self.message_ui.tools.discussion.take();
        if let Some(panel) = binding.as_mut() {
            panel.failed = status == "failed";
            panel.confirmed &= status != "loading";
            panel._refresh = cx.spawn(async move |_, _| {});
        }
        if let (Some(post), Some(server)) = (post, self.server.as_mut()) {
            let mut forum = ForumState::new(parent.clone(), cx);
            forum.post = Some(post);
            forum.expanded = true;
            server.forum = Some(forum);
            server.messages = Fetch::Ready(
                vec![
                    row(500, 102, "Deniz", "Saat 14.00 herkes için uygun mu?", &child),
                    row(501, 101, "Ada", "Bana uyar. Yeni taslakları da getiririm.", &child),
                    row(502, 103, "Ece", "Tamam, görüşürüz!", &child),
                ]
                .into(),
            );
            if status == "loading" {
                server.messages = Fetch::Loading;
            }
        }
        self.sync_drafts(cx);
        self.message_ui.tools.discussion = binding;
        cx.notify();
    }
}
