//! Offline DM examples for the native screenshot gallery. The synthetic session
//! comes from bench_start and no editor or OS file picker is opened.
use super::*;
use crate::{
    app_api::{DMChannel, DMLastMessage, UserMeta},
    home::{DmState, Fetch},
    rest::services::dm::notifications::DMNotificationSettings,
};
use gpui::{ListAlignment, ListState, ScrollHandle};

impl HomeView {
    pub(crate) fn bench_private_chat(&mut self, screen: &str, cx: &mut Context<Self>) -> bool {
        if matches!(screen, "dm-blocked-users" | "dm-blocked-groups") {
            self.bench_dm_blocked_tab(screen == "dm-blocked-groups", cx);
            return true;
        }
        if !matches!(
            screen,
            "dm-search"
                | "dm-search-long"
                | "dm-search-scrolled"
                | "dm-settings"
                | "dm-photo"
                | "dm-photo-open"
                | "dm-checks"
                | "dm-preview"
                | "dm-private-preview"
                | "dm-group-mention"
                | "dm-group-here"
                | "dm-group-broadcast"
                | "dm-group-checking"
                | "dm-group-editor"
                | "dm-group-retry"
                | "dm-last-messages"
                | "dm-forest"
                | "dm-sunset"
                | "dm-sunset-hover"
        ) {
            return false;
        }
        let Some(home) = self.data_mut() else { return false };
        let me = home.me.id;
        let peer = DMParticipant {
            user_id: 9,
            display_name: "İpek Aydın".into(),
            username: "ipek".into(),
            avatar_url: Some("jubbio-character://fasul_love".into()),
            ..Default::default()
        };
        let mut dm = DMChannel {
            channel_id: "42".into(),
            id: "42".into(),
            participant: Some(peer.clone()),
            pinned_at: Some("2026-11-22T09:00:00Z".into()),
            notification_settings: Some(DMNotificationSettings {
                notification_level: 1,
                ..Default::default()
            }),
            ..Default::default()
        };
        dm.last_message = Some(DMLastMessage {
            id: "107".into(),
            content: ":fasul_love: Plana baktın mı?".into(),
            author: Some(UserMeta {
                id: me,
                username: "Bench".into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        let group = DMChannel {
            channel_id: "43".into(),
            id: "43".into(),
            name: Some("Tasarım ekibi".into()),
            icon: Some("jubbio-character://topalak_wink".into()),
            is_group: true,
            owner_id: Some(8),
            notification_settings: Some(DMNotificationSettings {
                muted: true,
                ..Default::default()
            }),
            participants: vec![
                peer,
                DMParticipant {
                    user_id: 8,
                    display_name: "Bora Şen".into(),
                    username: "bora".into(),
                    avatar_url: Some("jubbio-character://jubik_wink".into()),
                    ..Default::default()
                },
            ],
            last_message: Some(DMLastMessage {
                id: "120".into(),
                content: "Planı yarın konuşalım :jubik_wow:".into(),
                author: Some(UserMeta {
                    id: 8,
                    username: "Bora".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        home.dms = vec![dm, group];
        let long = matches!(screen, "dm-search-long" | "dm-search-scrolled" | "dm-last-messages");
        if long {
            let long_name = "İpek Aydın • Arayüz Tasarımı ve Hareketli Grafikler Çalışma Grubu";
            home.dms[0].participant.as_mut().unwrap().display_name = long_name.into();
            home.dms[1].participants[0].display_name = long_name.into();
            home.dms[1].name =
                Some("Tasarım, animasyon ve oyun ekibi • Kış buluşması ve gelecek ayın etkinlik takvimi".into());
        }
        if screen.starts_with("dm-search") {
            self.bench_dm_hits(me, long, screen == "dm-search-scrolled", cx);
            return true;
        }
        if screen == "dm-last-messages" {
            for (i, (display, text, avatar)) in [
                (
                    "Ece",
                    ":fasul_love::fasul_wow::topalak_wink::jubik_love::topalak_love: Çok iyi!",
                    "fasul_wow",
                ),
                (
                    "Deniz Karaca",
                    "Haftalık değerlendirmeyi perşembe öğleden sonra yapalım mı?",
                    "topalak_love",
                ),
                ("Ada", "Merhaba <@1> :jubik_love:", "jubik_wow"),
                ("Emre", "Fotoğraflar için teşekkürler :fasul_wink:", "fasul_wink"),
                ("Güneş", ":topalak_love: Çok sevindim", "topalak_wow"),
            ]
            .into_iter()
            .enumerate()
            {
                let id = 700 + i as i64;
                home.dms.push(DMChannel {
                    id: id.to_string(),
                    channel_id: id.to_string(),
                    participant: Some(DMParticipant {
                        user_id: id,
                        username: format!("user{id}"),
                        display_name: display.into(),
                        avatar_url: Some(format!("jubbio-character://{avatar}")),
                        ..Default::default()
                    }),
                    last_message: Some(DMLastMessage {
                        id: (900 + i).to_string(),
                        content: text.into(),
                        author: Some(UserMeta {
                            id,
                            username: display.into(),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                    ..Default::default()
                });
            }
        }
        let editor = matches!(screen, "dm-group-checking" | "dm-group-editor" | "dm-group-retry");
        if editor || matches!(screen, "dm-group-mention" | "dm-group-here" | "dm-group-broadcast") {
            let group = &mut home.dms[1];
            if screen == "dm-group-broadcast" {
                group.notification_settings = Some(DMNotificationSettings { notification_level: 1, ..Default::default() });
                group.last_message = Some(DMLastMessage {
                    id: "224".into(), content: "@here".into(),
                    mentions: serde_json::json!({"mention_here":true}),
                    author: Some(UserMeta { id: me, username: "Bench".into(), ..Default::default() }),
                    ..Default::default()
                });
            }
            if editor {
                group.owner_id = Some(me);
            }
            group.participants.push(DMParticipant {
                user_id: me,
                username: "bench".into(),
                ..Default::default()
            });
            group.participants.push(DMParticipant {
                user_id: 10,
                username: "ece".into(),
                display_name: "Ece Kaya".into(),
                avatar_url: Some("jubbio-character://topalak_love".into()),
                ..Default::default()
            });
            let roster = crate::group_members::GroupMembers::new(group);
            let messages: Vec<Message> = [
                (8, "Yarınki atölye için afiş hazır mı?"),
                (9, "Son çizimleri ekledim. Birlikte bakabiliriz."),
                (me, "Renkleri çok beğendim!"),
                if screen == "dm-group-broadcast" { (me, "@here") } else { (10, "Yeni başlık da daha kolay okunuyor.") },
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (author, text))| {
                let p = group.participants.iter().find(|p| p.user_id == author).unwrap();
                Message {
                    id: (221 + i).to_string(),
                    mentions: if text == "@here" { serde_json::json!({"mention_here":true}) } else { Default::default() },
                    channel_id: "43".into(),
                    author_id: author.to_string(),
                    author: Some(UserMeta {
                        id: author,
                        username: p.username.clone(),
                        display_name: Some(p.display_name.clone()),
                        avatar_url: p.avatar_url.clone(),
                        ..Default::default()
                    }),
                    message_type: "default".into(),
                    content: text.into(),
                    created_at: format!("2026-11-28T13:12:{i:02}Z"),
                    ..Default::default()
                }
            })
            .collect();
            self.dm_profile_open = false;
            self.dm = Some(DmState {
                index: 1,
                messages: Fetch::Ready(messages.into()),
                scroll: ScrollHandle::new(),
                messages_list: ListState::new(0, ListAlignment::Bottom, px(0.)),
                pagination: Default::default(),
                profile: Default::default(),
                group_members: Some(roster),
            });
            self.realtime.status = crate::gateway::ConnectionStatus::Connected;
            self.rebuild_group_members(cx);
            if editor {
                let Some(scope) = self.current_dm_scope(true) else { return false };
                self.message_ui.conversation.current = Some(scope.clone());
                self.message_ui.conversation.offline_example = Some(scope);
                self.message_ui.conversation.live = true;
                let Some(mut form) = self.group_editor_state(cx) else { return false };
                form.access.request = Some(1);
                if screen != "dm-group-checking" {
                    let rights = (screen == "dm-group-editor").then(|| model::Rights { owner_id: me, bots: vec![] });
                    form.access.receive(1, rights);
                }
                self.edit_group = Some(form);
                return true;
            }
            if screen == "dm-group-broadcast" {
                return true;
            }
            self.composer.update(cx, |input, cx| {
                input.set_text(
                    if screen == "dm-group-mention" {
                        "Teşekkürler @ipe"
                    } else {
                        "Taslak hazır @"
                    },
                    cx,
                )
            });
            return true;
        }
        let messages: Vec<Message> = [
            (me, "Bu hafta için bir plan hazırladım."),
            (me, "Salı ya da çarşamba sana uyar mı?"),
            (9, "Çarşamba öğleden sonra buluşabiliriz."),
            (me, "Tamam."),
            (me, "O zaman çarşamba günü saat üçte buluşalım. Öncesinde taslakları paylaşacağım, toplantıda son kararları birlikte verebiliriz."),
            (me, "Fotoğrafı sana ayrıca gönderiyorum."),
            (me, ""), (9, ""), (9, ""),
        ].into_iter().enumerate().map(|(index, (author, text))| Message {
            id: (101 + index).to_string(), channel_id: "42".into(), author_id: author.to_string(),
            author: Some(UserMeta { id: author, username: if author == me { "Bench" } else { "İpek Aydın" }.into(), ..Default::default() }),
            flags: if text.is_empty() { model::PRIVATE_PHOTO } else { 0 },
            view_once_opened: index == 7,
            message_type: "default".into(),
            content: if text.is_empty() { "📷 ①" } else { text }.into(),
            created_at: format!("2026-11-28T12:15:{index:02}Z"),
            ..Default::default()
        }).collect();
        self.dm_profile_open = false;
        self.dm = Some(DmState {
            index: 0,
            messages: Fetch::Ready(messages.into()),
            scroll: ScrollHandle::new(),
            messages_list: ListState::new(0, ListAlignment::Bottom, px(0.)),
            pagination: Default::default(),
            profile: Default::default(),
            group_members: None,
        });
        self.realtime.status = crate::gateway::ConnectionStatus::Connected;
        let wants_settings = screen == "dm-settings";
        let wants_photo = matches!(screen, "dm-photo" | "dm-photo-open");
        let preview = matches!(screen, "dm-private-preview" | "dm-preview");
        let selected = screen == "dm-private-preview";
        let Some(scope) = self.current_dm_scope(true).filter(|s| s.channel == "42" && s.me == me) else {
            return false;
        };
        let state = &mut self.message_ui.conversation;
        state.offline_example = Some(scope.clone());
        state.current = Some(scope);
        state.clock = None;
        state.live = true;
        state.confirmed = true;
        state.request = None;
        state.standard.clear();
        state.settings = Some(Settings {
            enabled: true,
            mutual: true,
            read_through: Some("104".into()),
            theme: match screen {
                "dm-forest" => ThemeId::Forest,
                "dm-sunset" | "dm-sunset-hover" => ThemeId::Sunset,
                _ => ThemeId::Ocean,
            },
        });
        state.panel = if wants_settings {
            Some(Panel::Preferences)
        } else if wants_photo {
            Some(Panel::Receive("109".into()))
        } else {
            None
        };
        if screen == "dm-photo-open" {
            let pixels = image::RgbaImage::from_fn(480, 270, |x, y| image::Rgba([(x / 2) as u8, (y / 2) as u8, 150, 255]));
            state.texture = Some(Texture {
                width: 480.,
                height: 270.,
                image: Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)])),
                sample: true,
            });
        }
        if screen == "dm-sunset-hover" {
            self.message_ui.hovered_message = Some("105".into());
        }
        if preview {
            let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/desktop-app-logo.png");
            self.add_composer_paths("42".into(), vec![path], cx);
            if selected {
                self.toggle_private_preview("42", cx);
            }
        }
        true
    }

    pub(super) fn offline_conversation_example(&self) -> bool {
        use crate::session_refresh::Session;
        if self.bench.is_none() {
            return false;
        }
        let state = &self.message_ui.conversation;
        let Some(example) = state.offline_example.as_ref() else {
            return false;
        };
        state.texture.as_ref().is_none_or(|texture| texture.sample)
            && state.current.as_ref() == Some(example)
            && self.current_dm_scope(true).as_ref() == Some(example)
            && self
                .data()
                .is_some_and(|d| d.session.base() == crate::bench::OfflineSession.base())
    }
}
