//! Debug-only visual fixture. It never creates a voice engine, opens devices,
//! joins a room or emits sound effects. Uses the real conference renderer.
use super::*;

pub(super) fn tiles(count: usize) -> Vec<Tile> {
    let portrait = std::env::var("JUBBIO_VOICE_PREVIEW").is_ok_and(|mode| mode.contains("portrait"));
    (0..count).map(|index| Tile {
        key: format!("preview-{index}:camera"), user_id: format!("preview-{index}"),
        name: ["Deniz", "Ece", "Mert", "Ada", "Can", "Zeynep"][index % 6].into(),
        avatar_url: None, screen: portrait && index + 1 == count, mine: index == 0,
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

impl HomeView {
    pub(crate) fn voice_layout_preview(&mut self, mode: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let count = mode.split(',').next().and_then(|v| v.parse::<usize>().ok()).unwrap_or(3).clamp(1, 12);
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
        self.voice.panel.preview_count = Some(count);
        self.voice.guild_id = Some("preview".into());
        self.voice.channel_id = Some("preview".into());
        self.voice.self_mute = true;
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
            .into_any_element()
    }
}
