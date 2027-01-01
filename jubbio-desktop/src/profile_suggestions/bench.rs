//! Synthetic, network-free profile surfaces for the debug gallery.
use super::*;
use crate::{
    app_api::{DMChannel, DMParticipant, Friend, FriendMetadata, Presence},
    home::Fetch,
    profile_store::{Section, Update},
    rest::connections::{ConnectionProvider, UserConnection},
    server::{Line, member_of},
    user_settings::Tab,
};

fn spotify() -> UserConnection {
    UserConnection {
        id: "1001".into(),
        r#type: "spotify".into(),
        name: "Spotify".into(),
        provider_username: "deniz".into(),
        is_visible: true,
        ..Default::default()
    }
}

const PEER: i64 = 10;

fn decorate(user: i64, index: usize) {
    crate::name_style::set(user, None);
    crate::name_style::equip(user, crate::profile_effects::Choices([Some(index), Some(index), None]));
}

impl HomeView {
    pub(crate) fn bench_profile_parity(&mut self, case: &str, cx: &mut Context<Self>) {
        // e.g. profile-parity/dm/afterglow or profile-parity/popover/aurora
        let (case, opening) = case.split_once('/').map_or((case, None), |(surface, scene)| {
            (surface, crate::profile_effects::Choices::from_names([None, None, Some(scene)]).0[2])
        });
        let Some(data) = self.data_mut() else { return };
        let me = data.me.id;
        data.me.username = "selin".into();
        data.me.created_at = Some("2024-02-11T12:00:00Z".into());
        data.me.display_name = Some("Selin".into());
        data.me.avatar_effect = Some("crescent".into());
        decorate(data.me.id, 0);
        if case == "members" {
            self.bench_profile_members();
            return;
        }
        let links = json!([
            {"provider":"instagram","url":"https://www.instagram.com/deniz.ornek/","visible":true},
            {"provider":"website","url":"https://example.org/portfolyo","visible":true,"verified":true},
            {"provider":"x","url":"https://x.com/deniz","visible":false}
        ]);
        if matches!(
            case,
            "avatar"
                | "banner"
                | "profile"
                | "emoji"
                | "connections"
                | "identity"
                | "domain"
                | "pending"
                | "retry"
                | "visibility"
                | "empty"
                | "error"
                | "loading"
                | "restricted"
        ) {
            self.open_settings(cx);
            if matches!(case, "avatar" | "banner") {
                self.profile_open_upload(case == "avatar", cx);
                return;
            }
            if case == "emoji" {
                self.profile_status_edit(cx);
                if let Some(draft) = self.settings.as_mut().and_then(|s| s.profile.as_mut()) {
                    draft.status_emoji = "🦊".into();
                }
                return;
            }
            if case == "profile" {
                return;
            }
            // Seed after bench_start increments the page epoch to discard offline fetches.
            let case = case.to_owned();
            let view = cx.entity().downgrade();
            cx.defer(move |cx| {
                let _ = view.update(cx, |this, cx| {
                    let Some(state) = this.settings.as_mut() else { return };
                    state.active = Tab::Connections;
                    state.connections = Some(match case.as_str() {
                        "error" => Fetch::Failed("offline".into()),
                        "loading" => Fetch::Loading,
                        "empty" | "identity" => Fetch::Ready(Vec::new()),
                        "visibility" => {
                            state.connections_ui.editing = Some("spotify".into());
                            Fetch::Ready(vec![UserConnection {
                                is_visible: false,
                                provider_username: "deniz.ornek.uzun.kullanici.adi.2026".into(),
                                ..spotify()
                            }])
                        }
                        _ => Fetch::Ready(vec![spotify()]),
                    });
                    if case != "identity" {
                        state.connections_ui.providers =
                            [("spotify", "Spotify", "#1db954"), ("github", "GitHub", "#988cff")]
                                .into_iter()
                                .map(|(id, name, color)| ConnectionProvider {
                                    id: id.into(),
                                    name: name.into(),
                                    icon: id.into(),
                                    color: color.into(),
                                })
                                .collect();
                    }
                    let links = if matches!(case.as_str(), "empty" | "identity") {
                        json!([])
                    } else {
                        links
                    };
                    this.bench_profile_form(&case, links, cx);
                    if matches!(
                        case.as_str(),
                        "identity" | "domain" | "pending" | "retry" | "restricted"
                    ) {
                        cx.spawn(async move |this, cx| {
                            // The gallery first paints a wide window and then shrinks it.
                            // Follow layout changes only, preserving manual scroll otherwise.
                            let mut previous = None;
                            for delay in [200, 1700, 400, 400, 400, 400, 400] {
                                cx.background_executor().timer(Duration::from_millis(delay)).await;
                                let _ = this.update(cx, |this, cx| {
                                    if let Some(state) = this.settings.as_ref().filter(|s| s.active == Tab::Connections)
                                    {
                                        let scroll = &state.content_scroll;
                                        let bottom = scroll.max_offset().height;
                                        if previous != Some(bottom) {
                                            previous = Some(bottom);
                                            scroll.set_offset(gpui::point(px(0.), -bottom));
                                            cx.notify();
                                        }
                                    }
                                });
                            }
                        })
                        .detach();
                    }
                    cx.notify();
                });
            });
            return;
        }

        let status = match case {
            "activity" | "voice" => "online",
            "hidden" => "invisible",
            _ => "offline",
        };
        let peer = DMParticipant {
            user_id: PEER,
            username: "deniz".into(),
            display_name: "Deniz Örnek".into(),
            bio: Some("Oyunlar, çizim ve topluluklar.".into()),
            presence: Some(Presence {
                status: status.into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        data.friends.push(Friend {
            friend_id: PEER,
            friend_metadata: FriendMetadata {
                id: PEER,
                username: peer.username.clone(),
                display_name: peer.display_name.clone(),
                bio: peer.bio.clone(),
                ..Default::default()
            },
            presence: peer.presence.clone(),
            ..Default::default()
        });
        data.dms
            .retain(|dm| dm.participant.as_ref().is_none_or(|p| p.user_id != PEER));
        data.dms.insert(
            0,
            DMChannel {
                id: "100".into(),
                channel_id: "100".into(),
                participant: Some(peer),
                ..Default::default()
            },
        );
        let set = opening.unwrap_or(if case == "activity" { 8 } else { 5 });
        decorate(PEER, set);
        if opening.is_some() {
            crate::name_style::equip(PEER, crate::profile_effects::Choices([Some(set), Some(set), opening]));
        }
        self.stores.presence.insert(PEER.to_string(), json!({"status": status}));
        self.realtime.status = crate::gateway::ConnectionStatus::Connected;
        self.realtime.snapshot_ready = true;
        for (section, update) in [
            (Section::Badges, Update::Badges(Vec::new())),
            (Section::Connections, Update::Connections(vec![spotify()])),
            (Section::Note, Update::Note(None)),
            (Section::Friends, Update::Friends(Vec::new(), 0)),
            (Section::Guilds, Update::Guilds(Vec::new(), 0)),
        ] {
            let cache = &mut self.stores.profiles;
            if let Some(request) = cache.reserve(PEER, section.clone()) {
                cache.finish(PEER, section, request, Some(update));
            }
        }
        if case == "voice" {
            self.voice_profile_fixture();
            let guild = "qa-guild".to_owned();
            let cache = &mut self.stores.profiles;
            let section = Section::MemberDetails(guild.clone());
            if let Some(request) = cache.reserve(PEER, section.clone()) {
                let detail = crate::rest::guilds::GuildMemberDetail {
                    user_id: PEER,
                    guild_joined_at: Some("2025-07-10T09:15:00Z".into()),
                    account_created_at: Some("2022-03-12T10:18:00Z".into()),
                    ..Default::default()
                };
                cache.finish(
                    PEER,
                    section,
                    request,
                    Some(Update::MemberDetail(guild, Box::new(detail))),
                );
            }
        }
        if case == "dm" {
            // Use a complete local conversation. Opening a live DM also schedules
            // a history fetch which would race the offline gallery and replace it.
            let messages: Vec<crate::app_api::Message> = [
                (PEER, "Birazdan çizim odasına geçiyorum. Gelir misin?"),
                (me, "Olur, bugün ne çiziyoruz?"),
                (PEER, "Yeni karakter taslağını göstereceğim."),
            ]
            .into_iter()
            .enumerate()
            .map(|(index, (author, text))| crate::app_api::Message {
                id: (101 + index).to_string(),
                channel_id: "100".into(),
                author_id: author.to_string(),
                author: Some(crate::app_api::UserMeta {
                    id: author,
                    username: if author == me { "Selin" } else { "Deniz Örnek" }.into(),
                    ..Default::default()
                }),
                message_type: "default".into(),
                content: text.into(),
                created_at: format!("2026-11-28T12:1{index}:00Z"),
                ..Default::default()
            })
            .collect();
            self.dm_profile_open = true;
            self.dm = Some(crate::home::DmState {
                index: 0,
                messages: Fetch::Ready(messages.into()),
                scroll: gpui::ScrollHandle::new(),
                messages_list: gpui::ListState::new(0, gpui::ListAlignment::Bottom, px(0.)),
                pagination: Default::default(),
                profile: Default::default(),
                group_members: None,
            });
            crate::dm_profile::panel::reset();
            self.load_dm_profile(0, cx);
        } else if case == "popover" {
            self.open_user_popover(
                PEER,
                false,
                gpui::Bounds::new(gpui::point(px(300.), px(128.)), gpui::size(px(32.), px(32.))),
                cx,
            );
        } else {
            self.open_profile_modal_for(PEER, false, false, cx);
            if case == "mutual" {
                if let Some(state) = self.profile_modal.as_mut() {
                    state.friends_tab = false;
                    state.guilds = [("1", "Deniz'in Atölyesi", 2), ("2", "Müzik", 90), ("3", "Kitaplar", 20)]
                        .into_iter()
                        .map(|(id, name, count)| crate::rest::guilds::MutualGuildItem {
                            id: id.into(),
                            name: name.into(),
                            member_count: Some(count),
                            ..Default::default()
                        })
                        .collect();
                    state.guilds_count = state.guilds.len() as i64;
                    state.guilds_loading = false;
                }
            }
        }
        let mut card = json!({"joined":"2022-03-12","lastSeen":"day","links":links,"verified":true,
        "activities":[
            {"kind":"playing","title":"Kule Savunması"},
            {"kind":"listening","title":"Gece Yolculuğu"},
            {"kind":"playing","title":"Satranç"},
            {"kind":"listening","title":"Gün Batımı"}
        ]});
        if case == "activity" {
            card["gameActivity"] = json!({"title":"Kule Savunması","publisher":"Deniz Oyun",
                "mode":"Eşli", "state":"3. tur","startedAt":chrono::Utc::now().timestamp()-175,
                "remainingMs":60000,"rich":{"party":{"size":2,"max":4},"joinUrl":"https://example.org/oda"}});
        }
        if matches!(case, "dm" | "mutual" | "voice") {
            card["activities"] = json!([]);
            card["links"] = json!([card["links"][0].clone()]);
        }
        self.bench_profile_card(PEER, card, cx);
    }

    fn bench_profile_members(&mut self) {
        let mut rows = vec![Line::Header("Tasarım — 5".into(), "online:7".into())];
        let names = [
            "Deniz", "Ece", "Emir", "Ada", "Elif", "Selin", "Arda", "Ayşe", "Poyraz", "Duru",
        ];
        for (index, name) in names.into_iter().enumerate() {
            if index == 5 {
                rows.push(Line::Header(
                    format!("{} — 5", crate::i18n::tr("server.onlineMembers")),
                    "online:all".into(),
                ));
            }
            let user = PEER + index as i64;
            decorate(user, index);
            let roles = if index < 5 { vec!["7", "8"] } else { Vec::new() };
            let member = member_of(&json!({"user_id":user,"username":name,"roles":roles}), "online", 0);
            rows.push(Line::Member(member));
        }
        self.stores.guild_roles.insert(
            "qa-guild".into(),
            HashMap::from([
                (
                    "7".into(),
                    json!({"id":"7","name":"Tasarım","position":1,"hoist":true,"color":12292607,"unicode_emoji":"🎨"}),
                ),
                (
                    "8".into(),
                    json!({"id":"8","name":"Destek","position":2,"hoist":false,"unicode_emoji":"🌱"}),
                ),
            ]),
        );
        if let Some(server) = &mut self.server {
            server.show_members = Some(true);
            crate::members_sidebar::sync_list(&server.members_list, &mut server.members_keys, &rows);
            server.members = Fetch::Ready(rows);
        }
    }
}
