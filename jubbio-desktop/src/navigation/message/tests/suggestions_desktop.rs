//! GPUI settings controls. Only the loopback fixture receives saves, with the game overlay disabled.
use super::*;
use crate::user_settings::Tab;
use gpui::{Bounds, Pixels};

const ICONS: [&str; 4] = [
    "desktop-icon-classic",
    "desktop-icon-violet",
    "desktop-icon-ocean",
    "desktop-icon-coral",
];
const ALERTS: &str = "overlay-direct-alerts";
const PREVIEW: &str = "overlay-direct-preview";
const QUIET: &str = "overlay-direct-quiet";

fn paint(cx: &mut VisualTestContext) {
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
    }
}

fn settings<'a>(
    cx: &'a mut TestAppContext,
    server: &MockServer,
    tab: &str,
) -> (Entity<HomeView>, &'a mut VisualTestContext) {
    let (view, cx) = fixture(cx, server);
    cx.simulate_resize(size(px(1360.), px(1900.)));
    view.update(cx, |this, cx| {
        // The subscription entry in the common settings navigation normally loads a CDN icon.
        if let Some(url) = Tab::Subscription.icon_image() {
            let key = crate::media::optimized_url(url, 24, true);
            crate::media::seed_test_image(&key, Some((24, 24)), cx);
        }
        this.open_settings(cx);
        this.settings_user_select_tab(Tab::from_id(tab).expect("registered settings tab"), cx);
    });
    paint(cx);
    (view, cx)
}

fn visible(view: &Entity<HomeView>, cx: &mut VisualTestContext, tab: Tab, id: &'static str) -> Bounds<Pixels> {
    let (content, nav) = view.update(cx, |this, _| {
        let state = this.settings.as_ref().unwrap();
        assert!(state.active == tab && !state.saving);
        (state.content_scroll.bounds(), state.nav_scroll.bounds())
    });
    let control = cx.debug_bounds(id).unwrap_or_else(|| panic!("missing {id}"));
    assert!(
        control.size.width >= px(96.) && control.size.height >= px(36.),
        "{id}: {control:?}"
    );
    assert!(
        content.left() <= control.left()
            && control.right() <= content.right()
            && content.top() <= control.top()
            && control.bottom() <= content.bottom()
            && (control.left() >= nav.right() || control.right() <= nav.left()),
        "{id}: {control:?}, viewport: {content:?}, navigation: {nav:?}"
    );
    control
}

#[gpui::test]
fn appearance_hides_the_icon_picker_for_now(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (_, cx) = settings(cx, &server, "appearance");
    for id in ICONS {
        assert!(cx.debug_bounds(id).is_none(), "{id}");
    }
}

#[gpui::test]
#[ignore = "the icon picker is commented out of the appearance page"]
fn appearance_draws_all_four_icon_previews_inside_the_settings_pane(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = settings(cx, &server, "appearance");
    for width in [1360., 800.] {
        cx.simulate_resize(size(px(width), px(1900.)));
        paint(cx);
        let tiles = ICONS.map(|id| visible(&view, cx, Tab::Appearance, id));
        for (i, tile) in tiles.iter().enumerate() {
            assert!(tile.size.height >= px(80.), "missing icon or label: {tile:?}");
            for other in &tiles[..i] {
                assert!(
                    tile.left() >= other.right()
                        || tile.right() <= other.left()
                        || tile.top() >= other.bottom()
                        || tile.bottom() <= other.top(),
                    "overlapping icon choices: {tile:?}, {other:?}"
                );
            }
        }
        assert!(cx.debug_bounds(ALERTS).is_none());
        view.update(cx, |this, _| assert!(!this.settings.as_ref().unwrap().dirty));
    }
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
#[gpui::test]
fn in_game_direct_alert_controls_only_change_the_unsaved_draft(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = settings(cx, &server, "overlay");
    let (saved, runtime) = view.update(cx, |this, _| {
        (this.data().unwrap().me.settings.clone(), this.overlay.prefs.clone())
    });
    let requests = || {
        server
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.as_str() == "/api/v1/auth/me/settings")
            .count()
    };
    let before = requests();
    for id in ICONS.into_iter().chain([PREVIEW, QUIET]) {
        assert!(cx.debug_bounds(id).is_none(), "unexpected control: {id}");
    }
    let toggle = |cx: &mut VisualTestContext, id| {
        assert!(matches!(id, ALERTS | PREVIEW | QUIET));
        let control = visible(&view, cx, Tab::Overlay, id);
        cx.simulate_click(control.center(), Modifiers::none());
        paint(cx);
    };
    toggle(cx, ALERTS);
    let alerts = visible(&view, cx, Tab::Overlay, ALERTS);
    let preview = visible(&view, cx, Tab::Overlay, PREVIEW);
    let quiet = visible(&view, cx, Tab::Overlay, QUIET);
    assert!(alerts.bottom() <= preview.top() && preview.bottom() <= quiet.top());
    toggle(cx, PREVIEW);
    toggle(cx, QUIET);
    view.update(cx, |this, _| {
        let state = this.settings.as_ref().unwrap();
        let direct = state.overlay.prefs.direct;
        assert!(state.dirty && direct.enabled && direct.preview && direct.silent_sharing);
        assert!(!state.overlay_capture.editing && !state.saving);
        assert_eq!(state.overlay.prefs.chat, state.overlay.original.chat);
        assert_eq!(state.overlay.prefs.shortcut, state.overlay.original.shortcut);
        assert_eq!(this.overlay.prefs, runtime);
        assert_eq!(this.overlay.mode, crate::overlay::runtime::Mode::Hidden);
        assert_eq!(this.data().unwrap().me.settings, saved);
    });
    for id in [QUIET, PREVIEW, ALERTS] {
        toggle(cx, id);
    }
    view.update(cx, |this, _| {
        let state = this.settings.as_ref().unwrap();
        assert!(!state.dirty && !state.saving);
        assert_eq!(state.overlay.prefs, state.overlay.original);
        assert_eq!(this.data().unwrap().me.settings, saved);
    });
    assert!(cx.debug_bounds(PREVIEW).is_none() && cx.debug_bounds(QUIET).is_none());
    assert_eq!(requests(), before, "draft changes must not persist");
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod overlay_save {
    use super::*;
    use crate::overlay::{prefs::Prefs, runtime::Mode};
    use std::sync::mpsc;

    fn mock(
        mut reject: impl FnMut(usize) -> Option<&'static str> + Send + 'static,
    ) -> (MockServer, Arc<Mutex<Vec<Value>>>) {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = requests.clone();
        let server = MockServer::with_request(move |path, body| {
            if path != "/api/v1/auth/me/settings" {
                return response(path);
            }
            let attempt = {
                let mut requests = seen.lock().unwrap();
                requests.push(body);
                requests.len()
            };
            let rejection = reject(attempt);
            // A second device has changed quiet sharing and the chat widget since this panel opened.
            (
                rejection.unwrap_or("200 OK"),
                json!({
                    "success":rejection.is_none(),
                    "message":if rejection.is_none() { "SETTINGS_UPDATED" } else { "SETTINGS_REJECTED" },
                    "settings":{"overlay":{
                        "enabled":false, "directAlerts":true, "directPreview":false, "directSilentSharing":true,
                        "chat":{"enabled":false,"width":410}
                    },"voice":{"speakType":"newClientMode"}}
                }),
            )
        });
        (server, requests)
    }

    fn assert_inactive(this: &HomeView) {
        assert!(matches!(this.voice.status, crate::voice::VoiceStatus::Idle));
        assert!(!this.overlay.prefs.enabled && !this.overlay.interactive);
        assert!(this.overlay_shortcut_combo().is_none());
        assert_eq!(this.overlay.mode, Mode::Hidden);
    }

    fn edit<'a>(cx: &'a mut TestAppContext, server: &MockServer) -> (Entity<HomeView>, &'a mut VisualTestContext) {
        let (view, cx) = settings(cx, server, "overlay");
        let control = visible(&view, cx, Tab::Overlay, ALERTS);
        cx.simulate_click(control.center(), Modifiers::none());
        paint(cx);
        view.update(cx, |this, _| {
            assert_inactive(this);
            let state = this.settings.as_ref().unwrap();
            assert!(state.dirty && state.overlay.prefs.direct.enabled && !state.overlay.prefs.enabled);
        });
        (view, cx)
    }

    fn stale_save(cx: &mut TestAppContext, switch_account: bool) {
        const LIMIT: Duration = Duration::from_secs(4);
        let (signal, events) = mpsc::channel();
        let (release, wait) = mpsc::channel();
        let (server, requests) = mock(move |attempt| {
            if attempt != 1 || signal.send("arrived").is_err() || wait.recv_timeout(LIMIT).is_err() {
                return Some("504 Gateway Timeout");
            }
            let _ = signal.send("released");
            None
        });
        let (view, cx) = edit(cx, &server);
        let saved = json!({"overlay":{
            "enabled":false, "directAlerts":false, "directPreview":true, "directSilentSharing":false,
            "chat":{"enabled":false,"width":285}
        }});
        let original = Prefs::from_settings(&saved);
        let mut draft = original.clone();
        draft.chat.width = 360.;
        // The GPUI test dispatcher normally runs both queues on this thread. Start the save
        // here and drive only the blocking HTTP work on a worker while the server holds its reply.
        cx.run_until_parked();
        view.update(cx, |this, cx| this.settings_save_overlay(cx));
        assert!(cx.dispatcher.tick(false));
        let dispatcher = cx.dispatcher.clone();
        std::thread::scope(|scope| {
            let worker = scope.spawn(move || dispatcher.tick(true));
            assert_eq!(events.recv_timeout(LIMIT), Ok("arrived"));
            view.update(cx, |this, _| {
                assert!(this.settings.as_ref().unwrap().saving);
                let data = this.data_mut().unwrap();
                if switch_account {
                    data.me.id += 1;
                } else {
                    data.session = Arc::new(LocalSession(format!("http://{}", server.address)));
                }
                data.me.settings = saved.clone();
                this.overlay.prefs = original.clone();
                let state = this.settings.as_mut().unwrap();
                state.overlay.original = original.clone();
                state.overlay.prefs = draft.clone();
                // The replacement panel has a pending save of its own.
                state.saving = true;
                this.settings_recompute_dirty();
            });
            release.send(()).unwrap();
            assert_eq!(events.recv_timeout(LIMIT), Ok("released"));
            assert!(worker.join().unwrap());
        });
        paint(cx);
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            &[json!({"overlay":{"directAlerts":true}})]
        );
        view.update(cx, |this, _| {
            assert_inactive(this);
            assert_eq!(this.data().unwrap().me.settings, saved);
            assert_eq!(this.overlay.prefs, original);
            let state = this.settings.as_ref().unwrap();
            assert_eq!(state.overlay.original, original);
            assert_eq!(state.overlay.prefs, draft);
            assert!(state.dirty && state.saving);
        });
    }

    #[gpui::test]
    fn previous_account_cannot_finish_the_current_save(cx: &mut TestAppContext) {
        stale_save(cx, true);
    }

    #[gpui::test]
    fn new_session_for_the_same_user_ignores_old_success(cx: &mut TestAppContext) {
        stale_save(cx, false);
    }

    #[gpui::test]
    fn queued_save_never_leaves_after_an_account_switch(cx: &mut TestAppContext) {
        let (server, requests) = mock(|_| None);
        let (view, cx) = edit(cx, &server);
        view.update(cx, |this, cx| {
            this.settings_save_overlay(cx);
            assert!(this.settings.as_ref().unwrap().saving);
            this.data_mut().unwrap().me.id += 1;
        });
        paint(cx);
        assert!(requests.lock().unwrap().is_empty());
        view.update(cx, |this, _| {
            assert_inactive(this);
            assert!(!this.overlay.prefs.direct.enabled);
        });
    }

    #[gpui::test]
    fn server_changes_merge_without_committing_a_later_preview_edit(cx: &mut TestAppContext) {
        let (server, requests) = mock(|_| None);
        let (view, cx) = edit(cx, &server);
        view.update(cx, |this, cx| {
            this.settings_save_overlay(cx);
            let state = this.settings.as_mut().unwrap();
            assert!(state.saving);
            state.overlay.prefs.direct.preview = true;
            this.settings_recompute_dirty();
        });
        paint(cx);
        assert_eq!(
            requests.lock().unwrap().as_slice(),
            &[json!({"overlay":{"directAlerts":true}})]
        );
        view.update(cx, |this, _| {
            assert_inactive(this);
            let saved = Prefs::from_settings(&this.data().unwrap().me.settings);
            assert!(saved.direct.enabled && saved.direct.silent_sharing && !saved.direct.preview);
            assert_eq!(saved.chat.width, 410.);
            assert_eq!(this.overlay.prefs, saved);
            let state = this.settings.as_ref().unwrap();
            assert!(!state.saving && state.dirty);
            assert_eq!(state.overlay.original, saved);
            let mut draft = saved;
            draft.direct.preview = true;
            assert_eq!(state.overlay.prefs, draft);
        });
    }

    #[gpui::test]
    fn rejected_save_keeps_the_draft_for_explicit_retry(cx: &mut TestAppContext) {
        let (server, requests) = mock(|attempt| match attempt {
            1 => Some("409 Conflict"),
            2 => Some("500 Internal Server Error"),
            3 => Some("200 OK"), // success=false, even though an overlay snapshot is present
            _ => None,
        });
        let (view, cx) = edit(cx, &server);
        let saved = view.update(cx, |this, _| this.data().unwrap().me.settings.clone());
        for attempt in 1..=4 {
            view.update(cx, |this, cx| this.settings_save_overlay(cx));
            paint(cx);
            assert_eq!(
                *requests.lock().unwrap(),
                vec![json!({"overlay":{"directAlerts":true}}); attempt]
            );
            view.update(cx, |this, _| {
                assert_inactive(this);
                let state = this.settings.as_ref().unwrap();
                assert!(!state.saving && state.overlay.prefs.direct.enabled);
                if attempt < 4 {
                    assert!(state.dirty && !state.overlay.original.direct.enabled);
                    assert!(!this.overlay.prefs.direct.enabled);
                    assert_eq!(this.data().unwrap().me.settings, saved);
                } else {
                    assert!(!state.dirty && this.overlay.prefs.direct.enabled);
                    assert_eq!(state.overlay.original, state.overlay.prefs);
                }
            });
        }
    }
}
