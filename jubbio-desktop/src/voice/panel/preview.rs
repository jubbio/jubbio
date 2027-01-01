//! Debug-only visual fixture. It never creates a voice engine, opens devices,
//! joins a room or emits sound effects. Uses the real conference renderer.
use super::*;
use crate::voice::apps::App;

pub(super) fn tiles(count: usize) -> Vec<Tile> {
    let mode = std::env::var("JUBBIO_VOICE_PREVIEW").unwrap_or_default();
    let portrait = mode.contains("portrait");
    let gif = mode.contains("gif-tile");
    (0..count).map(|index| Tile {
        key: format!("preview-{index}:camera"),
        user_id: if mode.contains("tile-effect") { (7010 + index).to_string() } else { format!("preview-{index}") },
        name: ["Deniz", "Ece", "Mert", "Ada", "Can", "Zeynep"][index % 6].into(),
        avatar_url: (gif && index < 3).then(|| "https://fixture.invalid/gpui-voice.gif".into()),
        screen: portrait && index + 1 == count, mine: index == 0,
        speaking: index == 1, muted: index == 2, deafened: false,
        camera_on: false, frame: (portrait && index + 1 == count).then(portrait_frame), preview: None, skeleton: false, ringing: false, kickable: false, locally_muted: false,
    }).collect()
}

// Green top, red bottom and white side edges must all remain visible in a
// landscape tile. This fixture does not open capture devices or join a room.
fn portrait_frame() -> Arc<RenderImage> {
    static FRAME: std::sync::OnceLock<Arc<RenderImage>> = std::sync::OnceLock::new();
    FRAME.get_or_init(|| {
        let image = image::RgbaImage::from_fn(360, 800, |x, y| image::Rgba(
            if y < 40 { [40, 230, 90, 255] }
            else if y >= 760 { [240, 65, 65, 255] }
            else if x < 12 || x >= 348 { [255, 255, 255, 255] }
            else if y % 100 < 6 { [210, 210, 230, 255] }
            else { [30, 65, 130, 255] }
        ));
        Arc::new(RenderImage::new([image::Frame::new(image)]))
    }).clone()
}

#[cfg(test)]
#[gpui::test]
fn app_fixtures_stay_inside_the_room_without_starting_a_call(cx: &mut gpui::TestAppContext) {
    cx.update(jubbio_ui::init);
    cx.add_empty_window().update(|window, cx| {
        for mode in ["3,joining", "3,apps-grid", "3,apps-list", "3,apps-empty", "3,apps-search",
                     "3,seyir", "3,seyir-invalid", "3,seyir-player", "3,seyir-player-viewer", "3,seyir-player-mini"] {
            let view = cx.new(|cx| HomeView::create(cx, false));
            view.update(cx, |home, cx| {
                let _ = home.voice_layout_preview(mode, window, cx);
                assert!(home.voice.engine.is_none());
                assert!(!home.voice.panel.fullscreen);
                assert_eq!(home.voice_apps_open(), mode.contains("apps-"));
                assert_eq!(home.watch_participating(), mode.contains("seyir"));
                assert_eq!(home.watch_expanded(), mode.contains("seyir") && !mode.contains("mini"));
                if mode.contains("joining") {
                    assert_eq!(home.voice.snapshot.remote_members.len(), 2);
                    assert!(home.joining_voice_tile().is_some_and(|tile| tile.mine && !tile.skeleton));
                    assert!(home.voice.panel.pinned.is_none() && home.voice.panel.rank.is_empty());
                } else {
                    if mode == "3,seyir-player" {
                        home.voice.picker = Some(true);
                        assert!(!home.voice_escape(window, cx));
                        assert!(home.watch_participating());
                        home.voice.picker = None;
                    }
                    assert!(home.voice_app_escape(cx));
                    assert!(!home.voice_apps_open() && !home.watch_participating());
                }
            });
        }
    });
}

impl HomeView {
    fn preview_voice_apps(&mut self, count: usize, mode: &str, window: &mut Window, cx: &mut Context<Self>) {
        let tuval = mode.split(',').find_map(|part| part.strip_prefix("tuval-"));
        let app = if tuval.is_some() { App::Tuval } else { App::Seyir };
        let joining = mode.contains("joining");
        self.voice.status = if joining { VoiceStatus::Joining } else { VoiceStatus::Joined };
        self.voice.channel_name = Some("Genel Sohbet".into());
        self.voice.snapshot.identity = "preview-0".into();
        if !joining { self.voice.snapshot.phase = engine::Phase::Connected; }
        // Deliberately include other app users and old peers in the joining
        // fixture. Neither should appear in an app roster or the joining grid.
        let mut peers = std::collections::BTreeMap::new();
        let mut apps = std::collections::BTreeMap::new();
        for (i, tile) in tiles(count).into_iter().enumerate().skip(1) {
            peers.insert(tile.user_id.clone(), engine::RemoteMember {
                name: tile.name, sid: format!("fixture-{i}"), joined_at_ms: 1,
            });
            apps.insert(tile.user_id, if i % 2 == 1 { app } else { App::Social });
        }
        self.voice.snapshot.remote_members = Arc::new(peers);
        self.voice.snapshot.remote_apps = Arc::new(apps);
        if joining { return; }
        if mode.contains("apps-") {
            self.voice_app_picker_preview(mode, window, cx);
        } else if mode.contains("seyir") {
            self.preview_seyir(mode, window, cx);
        } else if let Some(state) = tuval {
            self.voice.panel.apps.preview_tuval = Some(state.to_owned());
        }
        if mode.contains("roster") {
            self.voice.panel.apps.roster = Some(app);
            window.request_animation_frame();
        }
    }

    pub(crate) fn voice_layout_preview(&mut self, mode: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let count = mode.split(',').next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(3).clamp(1, 12);
        let fresh = self.voice.panel.preview_count.is_none();
        if self.voice.panel.preview_count.is_none() && mode.contains("social") {
            if mode.contains("fullscreen") {
                // Wait until the native window is visible, like an actual click.
                let restore = mode.contains("restore");
                cx.spawn_in(window, async move |view, cx| {
                    cx.background_executor().timer(Duration::from_millis(750)).await;
                    let _ = view.update_in(cx, |this, window, cx| {
                        this.set_voice_fullscreen(true, window);
                        cx.notify();
                    });
                    if restore {
                        cx.background_executor().timer(Duration::from_secs(7)).await;
                        let _ = view.update_in(cx, |this, window, cx| {
                            this.voice_escape(window, cx);
                        });
                    }
                }).detach();
            }
            self.open_social_view(cx);
            if self.bench.is_some() {
                for index in 1..count {
                    self.voice.snapshot.mics.insert(format!("preview-{index}"), false);
                }
                let seconds = std::env::var("JUBBIO_BENCH_SECONDS").ok().and_then(|value| value.parse().ok()).unwrap_or(15);
                cx.spawn(async move |_, cx| {
                    cx.background_executor().timer(Duration::from_secs(seconds)).await;
                    std::process::exit(0);
                }).detach();
            }
        }
        if fresh && mode.contains("tile-effect") {
            for id in 7010i64..7013 {
                crate::name_style::set(id, None);
                crate::name_style::equip(id, crate::profile_effects::Choices([None, Some(5), None]));
            }
        }
        self.voice.panel.preview_count = Some(count);
        self.voice.guild_id = Some("preview".into());
        self.voice.channel_id = Some("preview".into());
        self.voice.self_mute = true;
        if fresh && ["apps-", "seyir", "tuval-", "joining"].iter().any(|key| mode.contains(*key)) {
            self.preview_voice_apps(count, mode, window, cx);
        }
        if mode.contains("focus") { self.voice.panel.pinned = Some(("preview-0".into(), false)); }
        let chat = mode.contains("chat").then(|| {
            // Exercise the production message list/composer, never a mock column.
            self.message_ui.read_only = true;
            let rows: Vec<crate::app_api::Message> = (0..6).map(|index| crate::app_api::Message {
                id: format!("preview-message-{index}"), author_id: "9".into(),
                author: Some(crate::app_api::UserMeta { id: 9, username: "Deniz".into(), ..Default::default() }),
                content: if index % 2 == 0 { "Oda sohbeti mesajı. Mesajlar ve yazma alanı aynı kartta.".into() } else { "Yayın ve sohbet yan yana görünüyor.".into() },
                created_at: "2026-11-26T18:00:00Z".into(), ..Default::default()
            }).collect();
            let meta = crate::chat::messages::ChatMeta::default();
            let items = crate::chat::messages::ChatHistory::from(rows).preview_rows();
            let list = gpui::ListState::new(items.len(), gpui::ListAlignment::Bottom, px(0.0));
            let body = self.chat_body(Some(items), meta, None, list, cx);
            let header = self.channel_chat_header("#", "Genel Sohbet".into(), None, cx);
            self.voice_chat_panel(header, body, cx)
        });
        if self.voice.panel.fullscreen {
            return self.voice_conference("preview", "preview", "Genel Sohbet", true, cx);
        }
        let conference = self.voice_conference("preview", "preview", "Genel Sohbet", false, cx);
        let menu = self.menu_element(cx);
        div().relative().size_full().flex().flex_col().bg(Theme::surface_base())
            .child(div().h(px(40.0)).flex_none().flex().items_center().px(px(16.0))
                .border_b_1().border_color(Theme::border_default()).text_color(Theme::text_muted()).text_size(px(12.0))
                .child("Ses odası · Geliştirici önizlemesi"))
            .child(div().flex_1().min_h_0().flex()
                .child(div().w(px(260.0)).flex_none().p(px(16.0)).border_r_1().border_color(Theme::border_default())
                    .bg(Theme::surface_raised()).text_color(Theme::text_secondary()).text_size(px(14.0))
                    .child(div().mb(px(24.0)).font_weight(FontWeight::SEMIBOLD).child("Jubbio"))
                    .child(div().flex().items_center().gap(px(8.0)).child(icon("icons/solar-volume-loud-bold-duotone.svg", 18.0, Theme::text_secondary())).child("Genel Sohbet")))
                .child(conference)
                .children(chat))
            .children(menu)
            .children(self.voice_app_picker_panel(window, cx))
            .into_any_element()
    }
}
