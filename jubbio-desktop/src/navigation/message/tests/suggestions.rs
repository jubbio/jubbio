//! Native window workflows with only a loopback test session.
use super::*;

fn redraw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
}

#[gpui::test]
fn title_bar_keeps_feedback_and_inbox_without_the_help_shortcut(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    redraw(cx);
    assert!(cx.debug_bounds("title-help").is_none());
    assert!(cx.debug_bounds("feedback-button").is_some());
    let button = cx.debug_bounds("inbox-button").unwrap();
    cx.simulate_click(button.center(), Modifiers::none());
    redraw(cx);
    let news = cx.debug_bounds("inbox-whats-new").expect("release notes in inbox");
    cx.simulate_click(news.center(), Modifiers::none());
    view.update(cx, |view, _| {
        assert!(!view.inbox.open);
        assert!(matches!(
            view.settings.as_ref().map(|s| s.active),
            Some(crate::user_settings::Tab::WhatsNew)
        ));
    });
}

#[gpui::test]
fn repeated_emoji_keeps_picker_until_an_ordinary_pick(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    redraw(cx);
    view.update(cx, |view, cx| {
        view.toggle_composer_picker(crate::chat::emoji_picker::Mode::Emoji, cx);
        assert!(view.message_ui.emoji_picker.is_some());
    });
    redraw(cx);
    view.update(cx, |view, cx| {
        let before = view.composer.read(cx).text().to_string();
        view.emoji_picker_select(":jubik_love:".to_owned(), true, cx);
        view.emoji_picker_select("😊".to_owned(), true, cx);
        assert!(view.message_ui.emoji_picker.is_some());
        view.emoji_picker_select(":topalak_wow:".to_owned(), false, cx);
        assert!(view.message_ui.emoji_picker.is_none());
        let text = view.composer.read(cx).text();
        assert!(text.contains(":jubik_love:😊:topalak_wow:") && text.contains(&before));
    });
}

fn alert_response(path: &str) -> (&'static str, Value) {
    match path {
        "/api/v1/auth/device-alerts" => (
            "200 OK",
            json!({"alerts":[{
                "id":"10000000-0000-4000-8000-000000000004", "browser":"Jubbio Desktop",
                "os":"Windows","createdAt":"2026-12-27T23:04:00Z"
            }]}),
        ),
        "/api/v1/auth/device-alerts/10000000-0000-4000-8000-000000000004" => ("200 OK", json!({"success":true})),
        _ => response(path),
    }
}

#[gpui::test]
fn acknowledging_a_new_device_removes_the_warning(cx: &mut TestAppContext) {
    let server = MockServer::with_response(alert_response);
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| view.refresh_device_alerts(true, cx));
    redraw(cx);
    let warning = cx.debug_bounds("device-alert-banner").expect("security notice");
    assert!(cx.debug_bounds("nexus-promo-banner").is_none());
    let dismiss = cx.debug_bounds("device-alert-dismiss-action").expect("read button");
    cx.simulate_click(dismiss.center(), Modifiers::none());
    redraw(cx);
    assert!(server.saw("/api/v1/auth/device-alerts/10000000-0000-4000-8000-000000000004"));
    assert!(cx.debug_bounds("device-alert-dismiss-action").is_none());
    let promo = cx.debug_bounds("nexus-promo-banner").expect("promo returns after acknowledgement");
    assert_eq!(promo, warning, "the replacement must not move the conversation");
}

#[gpui::test]
fn managing_an_unfamiliar_device_does_not_acknowledge_it(cx: &mut TestAppContext) {
    let server = MockServer::with_response(alert_response);
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| view.refresh_device_alerts(true, cx));
    redraw(cx);
    let manage = cx
        .debug_bounds("device-alert-session-action")
        .expect("manage devices button");
    cx.simulate_click(manage.center(), Modifiers::none());
    view.update(cx, |view, _| {
        assert!(matches!(
            view.settings.as_ref().map(|s| s.active),
            Some(crate::user_settings::Tab::Privacy)
        ));
    });
    assert!(!server.saw("/api/v1/auth/device-alerts/10000000-0000-4000-8000-000000000004"));
}
