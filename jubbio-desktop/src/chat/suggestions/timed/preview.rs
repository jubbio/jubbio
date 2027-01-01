//! Synthetic gallery content, restricted to the local chat-history fixture.
use super::*;
use crate::app_api::UserMeta;

impl HomeView {
    pub(crate) fn bench_message_extra(&mut self, case: &str, cx: &mut Context<Self>) {
        let Some((Some(guild), channel)) = self.open_scope() else {
            return;
        };
        if guild != "qa-guild" || channel != "qa-lobby" {
            return;
        }
        let case = case.rsplit('+').next().unwrap_or(case);
        let case = case.strip_prefix("message-").unwrap_or(case);
        let now = chrono::Utc::now();
        let messages = [
            (101, "Ada", "Hafta sonu için hazırlıklara başladım."),
            (102, "Deniz", "Buluşma noktasını netleştirelim mi?"),
            (103, "Ece", "Sahildeki kafenin yanındaki park bize uygun."),
            (104, "Emre", "Cumartesi öğleden sonra orada olabilirim."),
            (101, "Ada", "**Cumartesi 14.00** · Parkın girişinde buluşuyoruz."),
            (102, "Deniz", "Tamamdır, ben de katılıyorum."),
            (103, "Ece", "Yeni taslakları yanımda getireceğim."),
            (104, "Emre", "Süper, görüşürüz!"),
        ];
        let mut rows = messages
            .into_iter()
            .enumerate()
            .map(|(i, (id, name, content))| {
                let mut row = Message {
                    id: (491 + i).to_string(),
                    channel_id: channel.clone(),
                    guild_id: guild.clone(),
                    author_id: id.to_string(),
                    author: Some(UserMeta {
                        id,
                        username: format!("member_{id}"),
                        display_name: Some(name.into()),
                        ..Default::default()
                    }),
                    content: content.into(),
                    created_at: (now - chrono::Duration::minutes(29 - i as i64 * 3)).to_rfc3339(),
                    message_type: "default".into(),
                    ..Default::default()
                };
                if i == 4 && matches!(case, "pin" | "pin-permanent" | "pin-expired") {
                    row.is_pinned = true;
                    row.pinned_at = Some(row.created_at.clone());
                    row.pin_expires_at = match case {
                        "pin" => Some((now + chrono::Duration::minutes(42)).to_rfc3339()),
                        "pin-expired" => Some((now - chrono::Duration::seconds(1)).to_rfc3339()),
                        _ => None,
                    };
                }
                row
            })
            .collect::<Vec<_>>();
        if case == "edit-last" {
            let me = self.data().expect("chat-history fixture").me.id;
            rows[4].author_id = me.to_string();
            rows[4].author.as_mut().expect("chat-history author").id = me;
        } else if case == "nickname" {
            rows[4].content = "<@102> **Cumartesi 14.00** senin için uygun mu?".into();
            rows[4].mentions = serde_json::json!({
                "users":[{"id":102, "username":"deniz_k", "display_name":"Eski ad"}]
            });
        }
        if case.starts_with("audio") {
            // A short window keeps the first row above the visible page.
            let row = &mut rows[if case == "audio-floating" { 0 } else { 7 }];
            row.content.clear();
            row.attachments = vec![crate::app_api::Attachment {
                id: "771".into(),
                message_id: row.id.clone(),
                content_type: "audio/ogg".into(),
                filename: "voice.ogg".into(),
                url: "https://example.invalid/voice.ogg".into(),
                ..Default::default()
            }];
        } else if case == "verified" {
            for (row, id, name) in [(3, 177, "Takvim Botu"), (5, 178, "Deneme Botu")] {
                rows[row].author_id = id.to_string();
                rows[row].author = Some(UserMeta {
                    id,
                    is_bot: true,
                    username: format!("bot_{id}"),
                    display_name: Some(name.into()),
                    ..Default::default()
                });
            }
            self.stores.profiles.bench_verified_bot(177);
        }
        let voice_note = rows.iter().find_map(|row| row.attachments.first().cloned());
        let source = rows[4].clone();
        if let Some(server) = self.server.as_mut() {
            server.messages = Fetch::Ready(rows.into());
            server.pagination.has_more = false;
            server.pagination.loading_older = false;
            if case == "nickname" {
                let member = crate::server::member_of(
                    &serde_json::json!({
                        "user_id":102, "nickname":"Deniz Kaya", "display_name":"Deniz", "username":"deniz_k"
                    }),
                    "online",
                    0,
                );
                server.members = Fetch::Ready(vec![crate::server::Line::Member(member)]);
            }
            if let Fetch::Ready(groups) = &mut server.channels {
                for ch in groups.iter_mut().flat_map(|g| &mut g.channels) {
                    ch.effective_permissions = Some(u64::MAX);
                }
            }
        }
        self.sync_drafts(cx);
        self.message_ui.timed = Pins {
            session: Some(self.realtime.generation),
            ..Default::default()
        };
        self.message_pins = Default::default();
        self.message_pins.scope = self.open_scope();
        self.message_pins.rows = Fetch::Ready(source.is_pinned.then_some(source.clone()).into_iter().collect());
        if matches!(case, "pin-picker" | "pin-custom") {
            self.set_message_pin(&source, true, cx);
            if case == "pin-custom" {
                self.start_custom_pin(None, cx);
            }
        }
        if case.starts_with("mentions") {
            self.bench_fill_mentions(case);
        } else if case == "read-shortcut" {
            self.seed_read_shortcut_for_test("Alt+Shift+R");
            self.shortcuts_open = true;
        } else if case == "edit-last" {
            self.start_edit(&source, cx);
        } else if let Some(file) = voice_note.filter(|_| case != "audio") {
            self.play_message_audio(&file.message_id, &file, None, cx);
        }
        cx.notify();
    }
}
