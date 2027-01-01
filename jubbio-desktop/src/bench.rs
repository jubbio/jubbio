//! Frame-time bench for one screen, without an account or a network: `JUBBIO_BENCH=privacy` opens the window on the
//! settings panel's Privacy page filled with fixture data, scrolls it back and forth every frame and prints the
//! frame statistics (interval, render and draw time) every two seconds; `JUBBIO_BENCH_SECONDS` (default 10) ends it.
use crate::{home::{Fetch, HomeData, HomeView, Load}, session_refresh::{Access, Session}};
use std::time::{Duration, Instant};

pub(crate) mod settings;
#[cfg(debug_assertions)]
mod parity;

pub(crate) struct OfflineSession;

impl Session for OfflineSession {
    fn base(&self) -> String {
        "http://127.0.0.1:9".into()
    }
    fn access(&self) -> Result<Access, crate::api::ApiError> {
        Err(crate::api::ApiError::local("bench: offline"))
    }
    fn refresh(&self, _revision: u64) -> Result<Access, crate::api::ApiError> {
        Err(crate::api::ApiError::local("bench: offline"))
    }
    fn sign_out(&self) {}
}

/// Only isolated loopback fixtures accept requests, with a synthetic session.
struct FixtureSession;
impl Session for FixtureSession {
    fn base(&self) -> String { "http://127.0.0.1:17889".into() }
    fn access(&self) -> Result<Access, crate::api::ApiError> {
        Ok(Access { token: "fixture".into(), revision: 1 })
    }
    fn refresh(&self, _: u64) -> Result<Access, crate::api::ApiError> {
        Err(crate::api::ApiError::local("bench: offline"))
    }
    fn sign_out(&self) {}
}

/// Check only the known fixture immediately after the copy action, without
/// printing clipboard contents or writing anything to a real conversation.
#[cfg(debug_assertions)]
pub(crate) fn verify_sticker_copy(cx: &gpui::App, original: &[u8]) {
    let same = cx.read_from_clipboard().is_some_and(|item| {
        item.entries().iter().any(|entry| matches!(entry,
            gpui::ClipboardEntry::Image(image) if image.bytes.starts_with(original)
        ))
    });
    eprintln!("sticker fixture: original APNG preserved = {same}");
}

/// Frame bookkeeping kept in the view while the bench runs.
pub struct Bench {
    page: String,
    started: Instant,
    last_frame: Option<Instant>,
    window_start: Instant,
    intervals: Vec<f32>,
    renders: Vec<f32>,
    seconds: f32,
    first_draw: (u64, u64),
    first_phases: [u64; 6],
    first_measure: (u64, u64, u64),
    dialog_case: bool,
    dialog_start: Option<(Instant, u64, u64)>,
    manual: bool,
}

pub fn requested() -> Option<String> {
    std::env::var("JUBBIO_BENCH").ok().filter(|page| !page.is_empty())
}

fn percentile(values: &mut [f32], p: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    values[((values.len() - 1) as f32 * p) as usize]
}

impl HomeView {
    /// Replaces the account restore: fake data, no gateway, the page opened.
    pub(crate) fn bench_start(&mut self, page: String, cx: &mut gpui::Context<Self>) {
        use crate::rest::{devices::*, sessions::*, user::*};
        let (screen, dialog) = page.split_once('+').map_or((page.as_str(), None), |(screen, dialog)| (screen, Some(dialog.to_owned())));
        let mut me = crate::app_api::CurrentUser::default();
        me.id = 1;
        me.username = "bench".into();
        me.display_name = Some("Bench".into());
        me.email = Some("bench@example.com".into());
        if dialog.as_deref() == Some("guild-nav-conditions") {
            me.email_verified = Some(false);
        }
        me.has_password = Some(true);
        me.google_linked = true;
        me.settings = serde_json::json!({});
        if screen == "language-time" {
            me.settings = serde_json::json!({"appearance":{"language":crate::i18n::language()}});
        }
        // a conversation list like a real account has, so the page behind the panel costs what it really costs
        let dm_count: usize = std::env::var("JUBBIO_BENCH_DMS").ok().and_then(|value| value.parse().ok()).unwrap_or(40);
        let mut dms: Vec<crate::app_api::DMChannel> = (0..dm_count)
            .map(|i| crate::app_api::DMChannel {
                id: format!("dm-{i}"),
                channel_id: format!("{}", 100 + i),
                last_message_at: Some("2026-11-23T10:00:00Z".into()),
                participant: Some(crate::app_api::DMParticipant { user_id: 10 + i as i64, username: format!("kullanici{i}"), display_name: format!("Kullanıcı {i}"), ..Default::default() }),
                ..Default::default()
            })
            .collect();
        // Every mini background in the conversation list.
        if std::env::var_os("JUBBIO_BENCH_EFFECTS").is_some() {
            for (i, dm) in dms.iter_mut().enumerate().take(10) {
                crate::name_style::equip(10 + i as i64, crate::profile_effects::Choices([Some(i), None, None]));
                dm.last_message = Some(crate::app_api::DMLastMessage { content: "İkinci kata geldim, bekliyorum".into(), ..Default::default() });
            }
        }
        // Offline reproduction of the group header -> editor interaction.
        if page == "group-edit" {
            dms.insert(0, crate::app_api::DMChannel {
                id: "offline-group".into(),
                channel_id: "9000".into(),
                name: Some("Tasarım ekibi".into()),
                is_group: true,
                owner_id: Some(1),
                ..Default::default()
            });
        }
        let media_case = matches!(screen, "media-history" | "voice-media");
        let emoji_case = screen == "emoji-picker";
        let chat_case = emoji_case || media_case || matches!(screen, "chat-history" | "chat-search" | "stickers");
        let scroll_case = matches!(screen, "forum-list" | "forum-gallery" | "channel-list");
        let voice_case = matches!(screen, "voice-room" | "voice-media");
        let guilds = if chat_case || scroll_case || voice_case || screen == "server-settings" || screen.contains('/') { vec![crate::app_api::GuildSummary { id: "qa-guild".into(), name: "Jubbio Tasarım".into(), is_owner: Some(true), ..Default::default() }] } else { Vec::new() };
        let mut guilds = guilds;
        if screen == "rail" {
            me.settings = serde_json::json!({"appearance":{"navigationLayout":"vertical"}});
            for (id, name) in ["Atlas", "Bora", "Ceviz", "Deniz", "Ekin", "Fener", "Güneş", "Hazar",
                "Irmak", "Jale", "Kaya", "Lale", "Mavi", "Nehir", "Okyanus", "Poyraz"].into_iter().enumerate() {
                let id = (id + 1).to_string();
                let parent = match id.as_str() { "3" | "4" => Some("90"), "6" => Some("91"), _ => None };
                self.stores.guild_positions.insert(id.clone(), serde_json::json!({
                    "guild_id": id, "folder_id": parent, "position": format!("a{:02}0", id.parse::<u32>().unwrap()),
                }));
                guilds.push(crate::app_api::GuildSummary { id, name: name.into(), ..Default::default() });
            }
            for (id, name, position, color) in [("90", "Atölye", "a025", 0x8b5cf6), ("91", "Müzik", "a055", 0x14b8a6)] {
                self.stores.guild_folders.insert(id.into(), serde_json::json!({
                    "id": id, "name": name, "position": position, "color": color,
                }));
            }
        }
        if media_case {
            assert!(std::env::var_os("JUBBIO_IMAGE_CACHE").is_some(), "run tools/windows/media-fixture.ps1");
            for id in 0..24 {
                guilds.push(crate::app_api::GuildSummary {
                    id: format!("qa-{id}"), name: format!("Sunucu {id}"),
                    avatar_url: Some(format!("http://127.0.0.1:17889/icon-{id}.jpg")),
                    ..Default::default()
                });
            }
        }
        // The offline join gallery can follow a real settings link against the
        // loopback fixture. Never switch a normal app or benchmark session.
        let join_fixture = cfg!(test) && screen == "channel-list"
            && dialog.as_deref() == Some("guild-nav-conditions")
            && std::env::var("JUBBIO_BENCH_SAMPLE").as_deref() == Ok("join-settings");
        let session: crate::C = if matches!(screen, "stickers" | "rail") || join_fixture {
            std::sync::Arc::new(FixtureSession)
        } else {
            std::sync::Arc::new(OfflineSession)
        };
        self.load = Load::Ready(HomeData { session, me, guilds, dms, friends: Vec::new() });
        self.realtime.snapshot_ready = true;
        if screen == "chat-search" {
            self.realtime.status = crate::gateway::ConnectionStatus::Connected;
        }
        self.nav = crate::navigation::History::starting_at(crate::navigation::Route::Friends);
        // `shell` measures the application behind the panel alone
        #[cfg(debug_assertions)]
        let example = self.bench_open_example(screen, cx);
        #[cfg(not(debug_assertions))]
        let example = false;
        if example {
            // Fully seeded by the native feature example.
        } else if voice_case {
            // The loopback harness issues a receive-only token. Exercise the
            // actual room engine, participant grid and timers without a backend account.
            let token = std::env::var("JUBBIO_BENCH_ROOM_TOKEN").expect("run loopback.ps1 -Media ptt -RoomUi <exe>");
            self.bench_server_background("voice", cx);
            if !media_case { self.server.as_mut().unwrap().channel = Some("qa-chat".into()); }
            self.voice.guild_id = Some("qa-guild".into());
            self.voice.channel_id = Some("qa-chat".into());
            self.voice.channel_name = Some("test-kanalı".into());
            self.voice.status = crate::voice::VoiceStatus::Joining;
            self.voice.self_mute = true;
            self.voice.self_deaf = false;
            self.voice.prefs.push_to_talk = false;
            self.start_voice_engine("ws://127.0.0.1:17880".into(), token, std::sync::Arc::new(OfflineSession), false, cx);
        } else if chat_case {
            self.bench_server_background("text", cx);
            if !media_case { self.bench_chat(screen == "chat-search", false, screen == "stickers"); }
            if screen == "stickers" && std::env::var_os("JUBBIO_BENCH_PERSONAL").is_some() {
                cx.spawn(async move |view, cx| {
                    cx.background_executor().timer(Duration::from_millis(300)).await;
                    let _ = view.update(cx, |view, cx| {
                        view.toggle_composer_picker(crate::chat::emoji_picker::Mode::Stickers, cx);
                    });
                }).detach();
            }
            if emoji_case {
                // Use tools/sticker-fixture.mjs for animated server emoji without a signed-in account.
                let rows = (1..=20).map(|n| serde_json::json!({
                    "id": (1000 + n).to_string(), "name": format!("wave{n:02}"),
                    "animated": true, "available": true,
                    "image_url": format!("http://127.0.0.1:17889/stickers/{n}.png")
                })).collect();
                crate::gw_stores::replace(self.stores.guild_emojis.entry("qa-guild".to_owned()).or_default(), &serde_json::Value::Array(rows), "id");
                cx.spawn(async move |view, cx| {
                    cx.background_executor().timer(Duration::from_millis(300)).await;
                    let _ = view.update(cx, |view, cx| view.toggle_composer_picker(crate::chat::emoji_picker::Mode::Emoji, cx));
                }).detach();
            }
        } else if scroll_case {
            self.bench_server_background("text", cx);
            self.bench_scroll_fixture(screen, cx);
        } else if screen == "server-settings" {
            self.ss_fixture(cx);
            #[cfg(debug_assertions)]
            self.bench_server_sections(cx);
        } else if let Some(tab) = screen.strip_prefix("server-settings/") {
            self.bench_server_settings(tab, cx);
        } else if let Some((kind, tab)) = screen.strip_prefix("channel-settings/").and_then(|value| value.split_once('/')) {
            self.bench_server_background(kind, cx);
            self.bench_channel_settings(kind, tab, cx);
            settings::seed_permissions(&mut self.channel_settings.as_mut().unwrap().perms);
        } else if let Some(tab) = screen.strip_prefix("category-settings/") {
            self.bench_server_background("text", cx);
            self.bench_category_settings(tab, cx);
            settings::seed_permissions(&mut self.category_settings.as_mut().unwrap().perms);
        } else if screen == "group-edit" {
            self.open_dm(0, cx);
        } else if screen == "dashboard-widgets" {
            self.bench_dashboard_widgets(cx);
        } else if screen == "dashboard-scenes" {
            self.bench_dashboard_scenes(cx);
        } else if !matches!(screen, "shell" | "rail") {
            self.open_settings(cx);
            let tab = crate::user_settings::Tab::from_id(screen).unwrap_or(crate::user_settings::Tab::Privacy);
            self.settings_select_tab(tab, cx);
            #[cfg(debug_assertions)]
            if screen == "fuel" {
                self.bench_fuel_summary();
            }
        }
        if media_case {
            self.bench_chat(false, true, false);
            // Drive the real virtual list by wall time, independent of frame rate.
            // Visit the attachments in both directions. Leave the last view idle
            // to measure reclamation without synthesizing further scrolling.
            cx.spawn(async move |view, cx| {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                for index in (0..48).chain((0..47).rev()) {
                    if view.update(cx, |view, cx| {
                        if let Some(server) = &view.server {
                            server.messages_list.scroll_to(gpui::ListOffset { item_ix: index, offset_in_item: gpui::px(0.) });
                            cx.notify();
                        }
                    }).is_err() { return; }
                    cx.background_executor().timer(Duration::from_millis(135)).await;
                }
                eprintln!("bench-media sweep=complete");
            }).detach();
        }
        let devices: Vec<Device> = (0..5)
            .map(|i| Device {
                id: format!("device-{i}"),
                name: format!("Cihaz {i}"),
                r#type: [ItemDeviceType::Desktop, ItemDeviceType::Mobile, ItemDeviceType::Tablet][i % 3].clone(),
                is_trusted: i % 2 == 0,
                last_used: "2026-11-20T10:00:00Z".into(),
                created_at: "2026-10-01T10:00:00Z".into(),
                capabilities: DeviceCapabilities { browser: "Jubbio".into(), os: "Windows 11".into() },
                ..Default::default()
            })
            .collect();
        let sessions: Vec<Session> = (0..8)
            .map(|i| Session {
                id: format!("session-{i}"),
                device_id: format!("device-{}", i % 5),
                ip_address: format!("10.0.0.{i}"),
                is_active: i % 2 == 0,
                last_activity: "2026-11-23T10:00:00Z".into(),
                ..Default::default()
            })
            .collect();
        let mut privacy = PrivacyDashboardResponse::default();
        privacy.privacy_settings.two_factor_enabled = true;
        privacy.privacy_settings.two_factor_type = Some(PrivacyDashboardResponsePrivacySettingsTwoFactorType::App);
        privacy.privacy_settings.analytics_enabled = true;
        if let Some(state) = self.settings.as_mut() {
            // answers of the offline fetches must not replace the fixtures
            state.fetch_epoch += 1_000;
            state.privacy = Some(Fetch::Ready(privacy));
            state.sessions = Some(Fetch::Ready(sessions));
            state.devices.devices = Some(Fetch::Ready(devices));
            state.devices.stats = Some(SessionStats { total_sessions: 8, active_sessions: 4, sessions_last_24h: 3, ..Default::default() });
            state.devices.limit = Some(SessionLimit { current_sessions: 8, max_sessions: "10".into(), usage_percentage: Some(80.0) });
        }
        #[cfg(debug_assertions)]
        let dialog = dialog.filter(|case| !self.bench_variant(screen, case, cx));
        let now = Instant::now();
        self.bench = Some(Bench {
            page,
            started: now,
            last_frame: None,
            window_start: now,
            intervals: Vec::new(),
            renders: Vec::new(),
            seconds: std::env::var("JUBBIO_BENCH_SECONDS").ok().and_then(|value| value.parse().ok()).unwrap_or(10.0),
            first_draw: gpui::draw_stats(),
            first_phases: gpui::draw_phase_nanos(),
            first_measure: gpui::measure_stats(),
            dialog_case: dialog.is_some(),
            dialog_start: None,
            manual: std::env::var_os("JUBBIO_BENCH_MANUAL").is_some(),
        });
        #[cfg(debug_assertions)]
        self.bench_account_samples(cx);
        if std::env::var_os("JUBBIO_BENCH_SAMPLE").is_some() {
            cx.spawn(async move |view, cx| {
                let mut last = (0, 0);
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    let counts = (gpui::draw_stats().0, gpui::present_count());
                    if view.update(cx, |view, cx| {
                        if media_case || emoji_case { crate::media::bench_stats(cx); }
                        eprintln!("bench-idle draws={} presents={} joined={} participants={}",
                            counts.0 - last.0, counts.1 - last.1,
                            view.voice.status == crate::voice::VoiceStatus::Joined, view.voice.room_members().len());
                    }).is_err() { break; }
                    last = counts;
                }
            }).detach();
        }
        if let Some(dialog) = dialog {
            cx.spawn(async move |view, cx| {
                cx.background_executor().timer(Duration::from_millis(2250)).await;
                let _ = view.update(cx, |view, cx| {
                    let start = Instant::now();
                    if !view.bench_open_settings_dialog(&dialog, cx) {
                        eprintln!("bench-dialog-error[{dialog}] unavailable in fixture");
                        std::process::exit(2);
                    }
                    let bench = view.bench.as_mut().unwrap();
                    let draw = gpui::draw_stats();
                    bench.dialog_start = Some((start, draw.0, draw.1));
                    bench.window_start = Instant::now();
                    bench.last_frame = None;
                    bench.intervals.clear();
                    bench.renders.clear();
                    bench.first_draw = draw;
                    bench.first_phases = gpui::draw_phase_nanos();
                    bench.first_measure = gpui::measure_stats();
                    eprintln!("bench-dialog[{}] opened setup_ms={:.2}", bench.page, start.elapsed().as_secs_f64() * 1000.0);
                    cx.notify();
                });
            }).detach();
        }
        cx.notify();
    }

    fn bench_scroll_fixture(&mut self, screen: &str, cx: &mut gpui::Context<Self>) {
        use crate::app_api::{Channel, ChannelCategory};
        use serde_json::json;
        let state = self.server.as_mut().unwrap();
        if screen == "channel-list" {
            state.set_channels(Fetch::Ready((0..40).map(|group| ChannelCategory {
                category_id: format!("category-{group}"),
                category_name: format!("Kategori {group}"),
                channels: (0..25).map(|ix| Channel {
                    id: format!("channel-{group}-{ix}"), name: format!("proje-kanalı-{group}-{ix}"),
                    channel_type: if ix % 5 == 0 { "voice" } else { "text" }.into(),
                    effective_permissions: Some(u64::MAX),
                    ..Default::default()
                }).collect(),
                ..Default::default()
            }).collect()));
        } else {
            let channel = "qa-forum".to_owned();
            if let Fetch::Ready(categories) = &mut state.channels {
                categories[0].channels.push(Channel { id: channel.clone(), name: "forum".into(),
                    channel_type: "forum".into(), effective_permissions: Some(u64::MAX), ..Default::default() });
                state.sidebar_layout = None;
            }
            state.channel = Some(channel.clone());
            let mut forum = crate::forum::ForumState::new(channel, cx);
            forum.gallery = screen == "forum-gallery";
            forum.posts = Fetch::Ready((0..240).map(|ix| serde_json::from_value(json!({
                "id": (1000 + ix).to_string(), "guild_id": "qa-guild", "channel_id": "qa-forum",
                "thread_channel_id": (2000 + ix).to_string(), "title": format!("Forum konusu {ix}"),
                "author_id": 2, "author": {"id":2,"username":"test","display_name":"Deneme","avatar_url":""},
                "content": "Kaydırma testi için birden fazla satıra yayılan örnek tartışma metni. Forum listesinde yanıtlar ve etiketler birlikte yer alıyor.",
                "status": "open", "is_pinned": ix < 3, "is_locked": ix % 11 == 0,
                "is_private": false, "is_answered": ix % 7 == 0, "is_archived": false,
                "upvote_count": 2, "downvote_count": 0, "score": 2, "reply_count": ix,
                "view_count": ix, "thumbnail_url": "", "is_subscribed": ix % 3 == 0,
                "tags": [{"id":"1","name":"Tartışma","color":"#60a5fa","emoji":""}],
                "created_at":"2026-11-29T12:00:00Z", "updated_at":"2026-11-29T12:00:00Z",
                "last_activity_at":"2026-11-29T12:00:00Z"
            })).unwrap()).collect());
            state.forum = Some(forum);
        }
    }

    fn bench_chat(&mut self, search: bool, media: bool, stickers: bool) {
        use crate::app_api::{Message, UserMeta};
        use crate::rest::search::{SearchMessage, SearchMessageAuthor, SearchResponse, SearchResultItem};
        let count = if stickers { 4 } else if media { 60 } else if search { 120 } else { 500 };
        let rows: Vec<_> = (0..count)
            .map(|index| {
                let author_id = 100 + if media { index % 30 } else { index / 3 % 12 } as i64;
                let attachments = if media && index % 3 != 2 {
                    let (ext, content, width, height) = if index % 3 == 0 {
                        ("gif", "image/gif", 720, 400)
                    } else {
                        ("jpg", "image/jpeg", 1600, 900)
                    };
                    let filename = format!("post-{index}.{ext}");
                    vec![crate::app_api::Attachment {
                        id: (index + 1000).to_string(), message_id: index.to_string(),
                        url: format!("http://127.0.0.1:17889/{filename}"), filename,
                        content_type: content.into(), width: Some(width), height: Some(height),
                        ..Default::default()
                    }]
                } else { Vec::new() };
                Message {
                    attachments,
                    sticker_items: if stickers {
                        [9, 54321, 54322].into_iter().map(|id| crate::app_api::stickers::Sticker {
                            id: id.to_string(),
                            name: if id == 9 { "Groove".into() } else { format!("Test {id}") },
                            standard: id == 9,
                            animated: true,
                            image_url: format!("http://127.0.0.1:17889/stickers/{id}.png"),
                            ..Default::default()
                        }).collect()
                    } else { Vec::new() },
                    id: index.to_string(),
                    channel_id: "qa-lobby".into(),
                    author_id: author_id.to_string(),
                    author: Some(UserMeta {
                        id: author_id,
                        username: format!("Kullanıcı {author_id}"),
                        avatar_url: media.then(|| format!("http://127.0.0.1:17889/avatar-{author_id}.gif")),
                        ..Default::default()
                    }),
                    created_at: format!("2026-11-{:02}T10:{:02}:00Z", 10 + index / 60, index % 60),
                    content: if stickers { String::new() } else { format!("Mesaj {index} · {}", "Kaydırma sırasında metin ve satır ölçümü. ".repeat(index % 4 + 1)) },
                    ..Default::default()
                }
            })
            .collect();
        self.server.as_mut().unwrap().messages = Fetch::Ready(rows.into());
        if search {
            let state = &mut self.message_search;
            state.search_open = true;
            state.scope = Some((Some("qa-guild".into()), "qa-lobby".into()));
            let messages: Vec<_> = (0..250)
                .map(|index| SearchResultItem {
                    message: SearchMessage {
                        id: index.to_string(),
                        channel_id: "qa-lobby".into(),
                        author: SearchMessageAuthor {
                            id: 100 + index % 12,
                            username: format!("Kullanıcı {}", 100 + index % 12),
                            ..Default::default()
                        },
                        content: format!("Sonuç {index} · {}", "Aranan sözcük ve değişken uzunlukta sonuç metni. ".repeat(index as usize % 5 + 1)),
                        created_at: "2026-11-28T12:30:00Z".into(),
                        ..Default::default()
                    },
                    before: vec![SearchMessage {
                        id: format!("before-{index}"),
                        channel_id: "qa-lobby".into(),
                        author: SearchMessageAuthor { id: 11, username: "Atlas".into(), ..Default::default() },
                        content: "Önceki mesaj".into(),
                        created_at: "2026-11-28T12:29:00Z".into(),
                        ..Default::default()
                    }],
                    after: vec![SearchMessage {
                        id: format!("after-{index}"),
                        channel_id: "qa-lobby".into(),
                        author: SearchMessageAuthor { id: 12, username: "Nova".into(), ..Default::default() },
                        content: "Sonraki mesaj".into(),
                        created_at: "2026-11-28T12:31:00Z".into(),
                        ..Default::default()
                    }],
                })
                .collect();
            let results = crate::chat::search::SearchResults::from_page(
                SearchResponse { total_count: 275, messages },
            );
            state.search_list.reset(results.list_count());
            state.search = Some(Fetch::Ready(results));
        }
    }

    fn bench_server_background(&mut self, kind: &str, cx: &mut gpui::Context<Self>) {
        use crate::app_api::{Channel, ChannelCategory};
        self.select(Some(0), cx);
        let state = self.server.as_mut().unwrap();
        state.set_channels(Fetch::Ready(vec![ChannelCategory {
            category_id: "qa-category".into(),
            category_name: "Test kategorisi".into(),
            channels: vec![
                Channel { id: "qa-lobby".into(), name: "genel".into(), channel_type: "text".into(), ..Default::default() },
                Channel { id: "qa-chat".into(), name: "test-kanalı".into(), channel_type: kind.into(), ..Default::default() },
            ],
            ..Default::default()
        }]));
        state.channel = Some("qa-lobby".into());
        state.messages = Fetch::Ready(Default::default());
        state.members = Fetch::Ready(Vec::new());
    }

    /// Called at the start of every render: drives the scroll and counts the frame.
    pub(crate) fn bench_frame(&mut self, window: &mut gpui::Window) {
        #[cfg(debug_assertions)]
        if let Some(bench) = self.bench.as_ref().filter(|b| b.page == "rail") {
            if std::env::var_os("JUBBIO_RAIL_CHECK").is_some() {
                self.rail_bench_check(window, bench.started.elapsed());
            }
        }
        let Some(bench) = self.bench.as_mut() else { return };
        let now = Instant::now();
        if bench.last_frame.is_none() && bench.window_start == bench.started {
            let viewport = window.viewport_size();
            eprintln!(
                "bench-session[{}] jubbio={} viewport_dip={}x{} scale={:.2}",
                bench.page,
                env!("CARGO_PKG_VERSION"),
                f32::from(viewport.width),
                f32::from(viewport.height),
                window.scale_factor()
            );
            if let Some(gpu) = window.gpu_specs() {
                eprintln!(
                    "bench-gpu name={:?} software={} driver={:?} version={:?}",
                    gpu.device_name, gpu.is_software_emulated, gpu.driver_name, gpu.driver_info
                );
            }
        }
        if let Some(last) = bench.last_frame {
            bench.intervals.push(now.duration_since(last).as_secs_f32() * 1000.0);
        }
        bench.last_frame = Some(now);
        // a triangle wave over the whole page, about 3 seconds per sweep
        let settings_scroll = self.settings.as_ref().map(|s| &s.content_scroll)
            .or_else(|| self.server_settings.as_ref().map(|s| &s.content_scroll))
            .or_else(|| self.channel_settings.as_ref().map(|s| &s.content_scroll))
            .or_else(|| self.category_settings.as_ref().map(|s| &s.content_scroll));
        let dialog_form = self.channel_settings.as_ref().map(|s| &s.perms)
            .or_else(|| self.category_settings.as_ref().map(|s| &s.perms))
            .filter(|form| form.picker_open);
        if !bench.manual {
            let phase = (now.duration_since(bench.started).as_secs_f32() / 3.0).fract();
            let wave = if phase < 0.5 { phase * 2.0 } else { 2.0 - phase * 2.0 };
            let scroll_to_wave = |scroll: &gpui::ScrollHandle| {
                let max = f32::from(scroll.max_offset().height);
                scroll.set_offset(gpui::point(gpui::px(0.0), gpui::px(-max * wave)));
            };
            if bench.dialog_case {
                if let Some(form) = dialog_form {
                    scroll_to_wave(&form.picker_scroll);
                    scroll_to_wave(&form.role_list.0.borrow().base_handle);
                    scroll_to_wave(&form.member_list.0.borrow().base_handle);
                }
            } else if let Some(scroll) = settings_scroll {
                scroll_to_wave(scroll);
            } else if matches!(bench.page.as_str(), "chat-search" | "chat-history" | "channel-list" | "forum-list" | "forum-gallery") {
                let list = if bench.page == "chat-search" {
                    Some(&self.message_search.search_list)
                } else if bench.page == "channel-list" {
                    self.server.as_ref().map(|state| &state.channels_list)
                } else if matches!(bench.page.as_str(), "forum-list" | "forum-gallery") {
                    self.server.as_ref().and_then(|state| state.forum.as_ref()).map(|forum| &forum.list_scroll)
                } else {
                    self.server.as_ref().map(|state| &state.messages_list)
                };
                if let Some(list) = list {
                    list.scroll_to(gpui::ListOffset {
                        item_ix: (list.item_count().saturating_sub(if bench.page == "forum-gallery" { 4 } else if bench.page == "forum-list" { 8 } else { 16 }) as f32 * wave) as usize,
                        offset_in_item: gpui::px(0.0),
                    });
                }
            }
        }
        if bench.page != "server-settings" && !bench.manual { window.request_animation_frame(); }
    }

    /// Called at the end of every render with how long it took.
    pub(crate) fn bench_rendered(&mut self, took: Duration) {
        let Some(bench) = self.bench.as_mut() else { return };
        if let Some((start, draws, nanos)) = bench.dialog_start {
            let now = gpui::draw_stats();
            if now.0 > draws {
                eprintln!(
                    "bench-dialog[{}] next_frame_ms={:.2} draw_ms={:.2}",
                    bench.page,
                    start.elapsed().as_secs_f64() * 1000.0,
                    (now.1 - nanos) as f64 / (now.0 - draws) as f64 / 1_000_000.0,
                );
                bench.dialog_start = None;
            }
        }
        bench.renders.push(took.as_secs_f32() * 1000.0);
        let elapsed = bench.window_start.elapsed();
        if elapsed >= Duration::from_secs(2) {
            let (draws, nanos) = gpui::draw_stats();
            let _ = (draws, nanos);
            let draw_mean = gpui::draw_mean_ms_since(&mut bench.first_draw);
            let now_phases = gpui::draw_phase_nanos();
            let draws = draws.saturating_sub(0).max(1) as f64;
            let _ = draws;
            let frame_count = bench.intervals.len().max(1) as f64;
            let phases: [f64; 6] = std::array::from_fn(|index| now_phases[index].saturating_sub(bench.first_phases[index]) as f64 / frame_count / 1_000_000.0);
            bench.first_phases = now_phases;
            let measure = gpui::measure_stats();
            let measure_calls = measure.0.saturating_sub(bench.first_measure.0) as f64 / frame_count;
            let measure_ms = measure.1.saturating_sub(bench.first_measure.1) as f64 / frame_count / 1_000_000.0;
            bench.first_measure = measure;
            let frames = bench.intervals.len().max(1) as f32;
            let mean = bench.intervals.iter().sum::<f32>() / frames;
            let (p50, p95, max) = (percentile(&mut bench.intervals, 0.5), percentile(&mut bench.intervals, 0.95), percentile(&mut bench.intervals, 1.0));
            let render_mean = bench.renders.iter().sum::<f32>() / bench.renders.len().max(1) as f32;
            let render_max = percentile(&mut bench.renders, 1.0);
            eprintln!(
                "bench[{}] {:.0} fps | frame ms mean {:.2} p50 {:.2} p95 {:.2} max {:.2} | render ms mean {:.2} max {:.2} | draw ms mean {:.2} (prepaint {:.2} [build+request-layout {:.2}, compute-layout {:.2}] deferred-prepaint {:.2} paint {:.2} deferred-paint {:.2}) | layout nodes {} | text/list measure {:.0} calls {:.2} ms per frame",
                bench.page,
                1000.0 / mean.max(0.001),
                mean,
                p50,
                p95,
                max,
                render_mean,
                render_max,
                draw_mean,
                phases[0],
                phases[4],
                phases[5],
                phases[1],
                phases[2],
                phases[3],
                measure.2,
                measure_calls,
                measure_ms,
            );
            let budget_ms = 1000.0_f32 / 120.0;
            let over_budget = bench.intervals.iter().filter(|&&ms| ms > budget_ms).count();
            eprintln!(
                "bench-budget[{}] target=120 fps interval_budget_ms={budget_ms:.3} samples={} over_budget={over_budget}",
                bench.page,
                bench.intervals.len(),
            );
            bench.intervals.clear();
            bench.renders.clear();
            bench.window_start = Instant::now();
        }
        if bench.started.elapsed().as_secs_f32() >= bench.seconds {
            std::process::exit(0);
        }
    }
}
