use crate::home::HomeView;
use gpui::{self, Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, TestAppContext, VisualTestContext, point, px, size};

fn search_fixture(cx: &mut TestAppContext) -> (Entity<HomeView>, &mut VisualTestContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = HomeView::create(cx, false);
        view.bench_start("chat-search".into(), cx);
        view.bench = None;
        view
    });
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    view.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.message_search.search_input.read(cx).focus(window));
        window.draw(cx).clear();
    });
    (view, cx)
}

#[gpui::test]
fn wrapped_message_text_can_be_selected_across_lines(cx: &mut TestAppContext) {
    let (view, cx) = search_fixture(cx);
    let text = cx.debug_bounds("message-text-119-0").unwrap();
    assert!(text.size.height >= px(44.0));
    cx.simulate_event(MouseDownEvent {
        position: text.origin + point(px(2.0), px(10.0)),
        modifiers: Modifiers::none(),
        button: MouseButton::Left,
        click_count: 1,
        first_mouse: false,
    });
    cx.update(|window, cx| window.draw(cx).clear());
    cx.simulate_event(MouseMoveEvent {
        position: text.origin + point(px(30.0), px(32.0)),
        pressed_button: Some(MouseButton::Left),
        modifiers: Modifiers::none(),
    });
    cx.update(|window, cx| window.draw(cx).clear());
    view.update(cx, |view, _| {
        let selection = &view.message_ui.selection;
        assert_eq!(selection.key, "119");
        assert!(selection.selected().starts_with("Mesaj 119"));
        assert!(selection.selected().chars().count() > 40);
    });
}

#[gpui::test]
fn keyboard_reveals_the_result_and_opens_its_message(cx: &mut TestAppContext) {
    let (view, cx) = search_fixture(cx);
    assert!(cx.debug_bounds("message-search-panel").is_some());
    cx.simulate_keystrokes("up");
    view.update(cx, |view, _| assert_eq!(view.message_search.active_result, Some(0)));
    for _ in 0..12 {
        cx.simulate_keystrokes("down");
        cx.update(|window, cx| window.draw(cx).clear());
    }
    let panel = cx.debug_bounds("message-search-panel").unwrap();
    let row = cx.debug_bounds("search-result-12").unwrap();
    assert!(panel.contains(&row.center()));
    cx.simulate_keystrokes("enter");
    cx.update(|window, cx| window.draw(cx).clear());
    view.update(cx, |view, _| {
        assert!(!view.search_visible());
        assert_eq!(view.server.as_ref().unwrap().pagination.highlight.as_ref().map(|entry| entry.0.as_str()), Some("12"));
    });
}

#[gpui::test]
fn clicking_a_result_opens_the_message_and_escape_closes_the_panel(cx: &mut TestAppContext) {
    let (view, cx) = search_fixture(cx);
    let row = cx.debug_bounds("search-result-0").unwrap();
    cx.simulate_click(row.center(), Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    view.update(cx, |view, _| {
        assert!(!view.search_visible());
        assert_eq!(view.server.as_ref().unwrap().pagination.highlight.as_ref().map(|entry| entry.0.as_str()), Some("0"));
    });
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.toggle_search(window, cx));
        window.draw(cx).clear();
    });
    cx.simulate_keystrokes("escape");
    view.update(cx, |view, _| assert!(!view.search_visible()));
}

#[gpui::test]
fn attachment_preview_opens_rename_and_preserves_the_extension(cx: &mut TestAppContext) {
    let (view, cx) = search_fixture(cx);
    let path = std::path::PathBuf::from("original.txt");
    view.update(cx, |view, cx| {
        view.composer_attachments.insert("qa-lobby".into(), vec![path.clone()]);
        view.message_ui.attachment_preview = Some(("qa-lobby".into(), 0));
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear());
    let button = cx.debug_bounds("attachment-preview-rename").unwrap();
    cx.simulate_click(button.center(), Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    view.update(cx, |view, _| assert!(view.message_ui.attachment_rename.is_some()));
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("renamed");
    cx.simulate_keystrokes("enter");
    view.update(cx, |view, _| {
        assert!(view.message_ui.attachment_rename.is_none());
        assert_eq!(view.message_ui.attachment_names.get(&("qa-lobby".into(), path)).map(String::as_str), Some("renamed.txt"));
        assert!(view.message_ui.attachment_preview.is_some());
    });
}
