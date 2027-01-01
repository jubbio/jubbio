//! Offline cases exercise the same views and input handlers as a signed-in account.
//! Use JUBBIO_BENCH_MANUAL=1 to keep a case still for inspection.
use crate::home::HomeView;
use gpui::Context;

/// Open an offline example in a real GPU window, without reading a saved session
/// or changing the active window. The capture tool owns placement and closing.
#[cfg(all(test, windows))]
#[test]
#[ignore = "requires a desktop and an explicit JUBBIO_BENCH example"]
fn offline_gallery_window() {
    use gpui::{App, AppContext, Application, WindowOptions};
    let name = super::requested().expect("select an offline example");
    assert!(!matches!(name.split('+').next(), Some("voice-room" | "rail")));
    assert!(std::env::var_os("JUBBIO_BENCH_ROOM_TOKEN").is_none());
    Application::new().with_assets(crate::EmbeddedAssets).run(|cx: &mut App| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
        let size = gpui::size(gpui::px(1360.), gpui::px(860.));
        cx.open_window(
            WindowOptions {
                focus: false,
                show: false,
                window_bounds: Some(gpui::WindowBounds::Windowed(gpui::Bounds::centered(None, size, cx))),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Jubbio · Offline".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            |window, cx| {
                window.enable_button_press_feedback();
                gallery_pointer(window, cx);
                cx.new(|cx| HomeView::new(cx, None))
            },
        ).expect("open native example");
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() { cx.quit(); }
        }).detach();
    });
}

/// Drive the example through GPUI's ordinary hit testing. Calling this directly
/// avoids Windows immediately generating a leave event for an off-screen window.
#[cfg(all(test, windows))]
fn gallery_pointer(window: &gpui::Window, cx: &gpui::App) {
    use gpui::{point, px, InputEvent, MouseMoveEvent};
    let Ok(script) = std::env::var("JUBBIO_GALLERY_MOVES") else { return };
    window.spawn(cx, async move |cx| {
        let delay = |ms| gpui::Timer::after(std::time::Duration::from_millis(ms));
        for _ in 0..300 {
            if cx.update(|window, _| window.is_window_active()).unwrap_or(false) { break; }
            delay(50).await;
        }
        for row in script.split(';').take(80) {
            let tokens = row.split(',').map(str::parse::<u32>).collect::<Result<Vec<_>,_>>();
            let Ok(parts) = tokens else { return };
            let &[ms, x, y] = parts.as_slice() else { return };
            delay(u64::from(ms.min(12000))).await;
            if cx.update(|window, cx| {
                let input = MouseMoveEvent {
                    position: point(px(x as f32), px(y as f32)),
                    ..Default::default()
                };
                window.dispatch_event(input.to_platform_input(), cx);
                window.refresh();
                eprintln!("gallery move {x} {y} active={}", window.is_window_active());
            }).is_err() { return; }
        }
    }).detach();
}

impl HomeView {
    pub(super) fn bench_open_example(&mut self, screen: &str, cx: &mut Context<Self>) -> bool {
        #[cfg(all(test, windows))]
        if let Ok(mode) = std::env::var("JUBBIO_VOICE_PREVIEW") {
            if let Some((_, preference)) = mode.split_once("gif-tile-") {
                crate::media::bench_voice_gif(cx);
                self.voice.prefs.avatar_animation = crate::voice::prefs::AvatarAnimation::parse(preference);
            }
        }
        if let Some(case) = screen.strip_prefix("share-audio/") {
            self.bench_server_background("text", cx);
            self.bench_share_audio(case);
        } else if screen == "dm-social-invite" {
            self.bench_dm_social(cx);
        } else if let Some(case) = screen.strip_prefix("bot-tools/") {
            self.bench_bot_tools(case, cx);
        } else if let Some(case) = screen.strip_prefix("profile-parity/") {
            if matches!(case, "members" | "voice") {
                self.bench_server_background("text", cx);
            }
            self.bench_profile_parity(case, cx);
        } else {
            return screen.starts_with("dm-") && self.bench_private_chat(screen, cx);
        }
        true
    }

    /// Consume only known variants. Other suffixes are ordinary timed settings dialogs.
    pub(super) fn bench_variant(&mut self, screen: &str, case: &str, cx: &mut Context<Self>) -> bool {
        match screen {
            #[cfg(all(test, windows))]
            "chat-history" if case == "reaction-names" => self.bench_reaction_names(),
            "chat-history" if case.starts_with("roster-") => self.bench_member_roster(case, cx),
            "chat-history" if case.starts_with("thread-") => {
                let state = &case["thread-".len()..];
                self.seed_message_thread_preview(!matches!(state, "open" | "new" | "denied"), state, cx);
            }
            "chat-history" if case.starts_with("poll-") || case == "character-emoji" => {
                self.bench_polls_forum(case, cx);
            }
            "chat-history" if case.starts_with("message-") => self.bench_message_extra(case, cx),
            "forum-list" | "forum-gallery" if case.starts_with("forum-") => self.bench_polls_forum(case, cx),
            "channel-list" if case.starts_with("guild-nav-") => return self.bench_guild_navigation(case, cx),
            "voice" => return self.bench_voice_settings(case, cx),
            _ => return false,
        }
        true
    }

    pub(super) fn bench_server_sections(&mut self, cx: &mut Context<Self>) {
        match std::env::var("JUBBIO_PARITY").as_deref() {
            Ok("roles" | "roles-list") => self.ss_role_preview_fixture("list", cx),
            Ok("roles-general") => self.ss_role_preview_fixture("general", cx),
            Ok("roles-permissions") => self.ss_role_preview_fixture("permissions", cx),
            Ok("roles-grants") => self.ss_role_preview_fixture("grants", cx),
            Ok("roles-mfa") => self.ss_role_preview_fixture("mfa", cx),
            Ok("roles-fuel") => self.ss_role_preview_fixture("fuel", cx),
            Ok("roles-install") => self.ss_role_preview_fixture("install", cx),
            Ok("roles-assurance") => self.ss_role_preview_fixture("assurance", cx),
            Ok("roles-manage") => self.ss_role_preview_fixture("manage", cx),
            Ok("roles-new") => self.ss_role_preview_fixture("new", cx),
            Ok("roles-loading") => self.ss_role_preview_fixture("loading", cx),
            Ok("roles-error") => self.ss_role_preview_fixture("error", cx),
            Ok(name) if name == "bans" || name.starts_with("bans-") => self.ss_bans_review_fixture(cx),
            _ => {}
        }
    }
}
