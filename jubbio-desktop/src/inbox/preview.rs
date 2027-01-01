//! Populates both the summary and full preview caches without issuing API requests.
use super::*;
use crate::app_api::{Message, UserMeta};
use serde_json::json;

impl HomeView {
    pub(crate) fn bench_fill_mentions(&mut self, case: &str) {
        if !self
            .open_scope()
            .is_some_and(|(guild, channel)| guild.as_deref() == Some("qa-guild") && channel == "qa-lobby")
        {
            return;
        }
        let mut inbox = InboxUi {
            open: true,
            fetched: Some(Instant::now()),
            ..Default::default()
        };
        inbox.mentions.all = case == "mentions-all";
        inbox.mentions.busy = case == "mentions-loading";
        inbox.mentions.failed = case == "mentions-error";
        if !matches!(case, "mentions" | "mentions-all") {
            self.inbox = inbox;
            return;
        }
        // The preview cache is only readable while the READY snapshot is
        // current. No gateway is attached and every preview is prepopulated.
        self.realtime.status = crate::gateway::ConnectionStatus::Connected;
        let now = chrono::Utc::now();
        for (index, (author, channel, content, read)) in [
            ("Ada", "genel", "Cumartesi **14.00** senin için de uygun mu?", false),
            ("Deniz", "tasarım", "Yeni renkleri beğendin mi?", true),
            ("Emre", "genel", "Buluşma noktasını birlikte netleştirelim mi?", false),
            ("Ece", "genel", "Dünkü toplantı notlarını ekledim.", true),
        ]
        .into_iter()
        .enumerate()
        {
            let id = 101 + index as i64;
            let message = (498 - index).to_string();
            let channel_id = if channel == "genel" { "qa-lobby" } else { "qa-chat" };
            let created = (now - chrono::Duration::minutes(4 + 11 * index as i64)).to_rfc3339();
            let item = mention_item(json!({
                "id":message, "message_id":message, "channel_id":channel_id, "channel_name":channel,
                "guild_id":"qa-guild", "guild_name":"Jubbio Tasarım", "author_id":id,
                "author":{"id":id, "username":format!("member_{id}"), "display_name":author},
                "content":content, "created_at":created, "read":read
            }));
            let key = format!("{channel_id}:{message}");
            inbox.previews_requested.insert(key.clone());
            inbox.previews.insert(
                key,
                Some(Message {
                    id: message,
                    author_id: id.to_string(),
                    author: Some(UserMeta {
                        id,
                        username: format!("member_{id}"),
                        display_name: Some(author.into()),
                        ..Default::default()
                    }),
                    created_at: created,
                    content: content.into(),
                    message_type: "default".into(),
                    guild_id: "qa-guild".into(),
                    channel_id: channel_id.into(),
                    ..Default::default()
                }),
            );
            if !read {
                inbox.rows.push(item.clone());
            }
            inbox.mentions.rows.push(item);
        }
        prepare_mentions(&mut inbox.mentions, &inbox.markers);
        self.inbox = inbox;
    }
}
