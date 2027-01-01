use super::*;
use gpui::{size, Modifiers, TestAppContext, VisualTestContext};

// Mount the production popup and room surface without a LiveKit engine or
// saved account. The preview account (0) never writes a settings file.
struct Room(Entity<HomeView>, &'static str);

impl Render for Room {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.0.update(cx, |home, cx| {
            home.viewport_w = f32::from(window.viewport_size().width);
            home.viewport_h = f32::from(window.viewport_size().height);
            home.voice.panel.viewport = (home.viewport_w, home.viewport_h);
            if home.voice.guild_id.is_none() {
                home.voice.guild_id = Some("preview".into());
                home.voice.channel_id = Some("preview".into());
                home.voice.status = VoiceStatus::Joined;
                if self.1 == "tuval-board" {
                    home.voice.panel.apps.preview_tuval = Some("board".into());
                } else if self.1.starts_with("seyir") {
                    home.preview_seyir(self.1, window, cx);
                } else {
                    home.voice_app_picker_preview(self.1, window, cx);
                }
            }
            home.pump_voice_apps(window, cx);
            div()
                .relative()
                .size_full()
                .children(home.voice_app_stage(cx))
                .children(home.voice_app_picker_panel(window, cx))
        })
    }
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
}

fn click(cx: &mut VisualTestContext, key: &'static str) {
    let center = cx.debug_bounds(key).expect(key).center();
    cx.simulate_mouse_move(center, None, Modifiers::none());
    cx.simulate_click(center, Modifiers::none());
    draw(cx);
}

fn setup<'a>(cx: &'a mut TestAppContext, mode: &'static str) -> (Entity<HomeView>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    let (room, cx) = cx.add_window_view(move |_, cx| Room(cx.new(|cx| HomeView::create(cx, false)), mode));
    (room.read_with(cx, |room, _| room.0.clone()), cx)
}

#[gpui::test]
fn picker_keeps_stars_local_and_opens_the_selected_room_app(cx: &mut TestAppContext) {
    let (home, cx) = setup(cx, "apps-list");
    cx.simulate_resize(size(px(1280.), px(800.)));
    draw(cx);
    draw(cx);
    let picker = cx.debug_bounds("voice-apps-picker").expect("picker");
    assert!((f32::from(picker.size.width) - 576.).abs() <= 2.);
    let first = cx.debug_bounds("voice-app-seyir").unwrap();
    let second = cx.debug_bounds("voice-app-tuval").unwrap();
    assert!(first.bottom() <= second.top());
    click(cx, "voice-app-tuval-star");
    assert!(cx.debug_bounds("voice-apps-picker").is_some());
    click(cx, "voice-app-filter-1");
    assert!(cx.debug_bounds("voice-app-social-room").is_none());
    click(cx, "voice-app-layout");
    let first = cx.debug_bounds("voice-app-tuval").unwrap();
    let second = cx.debug_bounds("voice-app-seyir").unwrap();
    assert!(first.right() <= second.left());
    cx.simulate_resize(size(px(378.), px(680.)));
    draw(cx);
    let narrow = cx.debug_bounds("voice-apps-picker").unwrap();
    assert!(narrow.left() >= px(0.) && narrow.right() <= px(378.));
    assert!(narrow.top() >= px(0.) && narrow.bottom() <= px(680.));
    let first = cx.debug_bounds("voice-app-tuval").unwrap();
    let second = cx.debug_bounds("voice-app-seyir").unwrap();
    assert!(first.bottom() <= second.top());
    cx.simulate_resize(size(px(1280.), px(800.)));
    draw(cx);
    click(cx, "voice-app-seyir");
    assert!(cx.debug_bounds("voice-apps-picker").is_none());
    assert!(cx.debug_bounds("seyir-youtube").is_some());
    assert!(home.read_with(cx, |home, _| home.watch_participating() && home.voice.engine.is_none()));
    click(cx, "voice-app-close-surface");
    assert!(!home.read_with(cx, |home, _| home.watch_participating()));
}

#[gpui::test]
fn tuval_title_aligns_with_room_controls_and_stays_clickable(cx: &mut TestAppContext) {
    let (_, cx) = setup(cx, "tuval-board");
    for width in [1570., 820., 819., 661., 660., 380., 1120.] {
        cx.simulate_resize(size(px(width), px(620.)));
        draw(cx);
        draw(cx);
        let title = cx.debug_bounds("tuval-boards").unwrap();
        let people = cx.debug_bounds("voice-app-participants").unwrap();
        let close = cx.debug_bounds("voice-app-close-surface").unwrap();
        if width > 660. {
            assert_eq!(title.center().y, people.center().y);
            assert_eq!(title.center().y, close.center().y);
            assert!(people.right() < title.left() && title.right() < close.left());
        } else {
            assert!(title.top() > people.bottom());
        }
    }
    click(cx, "voice-app-close-surface");
    assert!(cx.debug_bounds("tuval-boards").is_none());
}

#[gpui::test]
fn seyir_controls_fit_narrow_wide_and_mini_players(cx: &mut TestAppContext) {
    let (_, cx) = setup(cx, "seyir-player");
    for width in [300., 360., 414., 738., 802., 842., 1250.] {
        cx.simulate_resize(size(px(width), px(570.)));
        draw(cx);
        let bar = cx.debug_bounds("seyir-control-bar").unwrap();
        for key in [
            "voice-app-participants",
            "watch-back",
            "watch-toggle",
            "watch-forward",
            "watch-seek",
            "watch-cc",
            "watch-change",
            "watch-stop",
            "watch-expand",
            "watch-hide",
        ] {
            let control = cx.debug_bounds(key).expect(key);
            assert!(
                control.size.width > px(0.)
                    && control.left() >= bar.left()
                    && control.right() <= bar.right()
                    && control.top() >= bar.top()
                    && control.bottom() <= bar.bottom(),
                "{key} at width {width} is {control:?} in {bar:?}"
            );
        }
        let toggle = cx.debug_bounds("watch-toggle").unwrap();
        assert!(cx.debug_bounds("watch-back").unwrap().right() <= toggle.left());
        assert!(cx.debug_bounds("watch-forward").unwrap().left() >= toggle.right());
    }
    click(cx, "watch-expand");
    assert!(cx.debug_bounds("watch-player").unwrap().size.width <= px(448.));
    click(cx, "watch-expand");
    assert!(cx.debug_bounds("watch-player").unwrap().size.width > px(448.));
    click(cx, "watch-hide");
    assert!(cx.debug_bounds("watch-player").is_none());
}

#[gpui::test]
fn seyir_viewer_only_has_local_actions_and_a_read_only_timeline(cx: &mut TestAppContext) {
    let (_, cx) = setup(cx, "seyir-player-viewer");
    cx.simulate_resize(size(px(410.), px(560.)));
    draw(cx);
    for key in ["watch-progress", "watch-cc", "watch-expand", "watch-hide"] {
        assert!(cx.debug_bounds(key).is_some(), "missing {key}");
    }
    for key in [
        "watch-seek",
        "watch-toggle",
        "watch-back",
        "watch-forward",
        "watch-change",
        "watch-stop",
    ] {
        assert!(cx.debug_bounds(key).is_none(), "unexpected {key}");
    }
}
