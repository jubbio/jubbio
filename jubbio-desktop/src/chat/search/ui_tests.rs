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
fn selecting_a_member_applies_a_named_filter_and_clicking_the_chip_removes_it(cx: &mut TestAppContext) {
    let (view, cx) = search_fixture(cx);
    cx.simulate_input("from:atlas");
    view.update(cx, |view, cx| {
        view.message_search.member_search_task = None;
        view.message_search.member_search = Some(("atlas".into(), Some(vec![
            crate::rest::guilds::GuildMemberListItem {
                user_id: 12208,
                username: "atlas".into(),
                display_name: Some("Atlas".into()),
                ..Default::default()
            },
        ])));
        cx.notify();
    });
    cx.simulate_keystrokes("enter");
    cx.update(|window, cx| window.draw(cx).clear());
    view.update(cx, |view, cx| {
        let state = &view.message_search;
        assert_eq!(state.search_input.read(cx).text(), "");
        assert!(state.search.is_some());
        let params = state.query_params("welcome");
        assert_eq!(params.author_id.as_deref(), Some("12208"));
        assert_eq!(params.content.as_deref(), Some("welcome"));
    });

    let chip = cx.debug_bounds("search-remove-from:12208").unwrap();
    cx.simulate_click(chip.center(), Modifiers::none());
    view.update(cx, |view, _| {
        assert!(!view.message_search.has_selected_filters());
        assert!(view.message_search.search.is_none());
    });
}

#[gpui::test]
fn result_card_contains_context_and_filters_open_without_discarding_results(cx: &mut TestAppContext) {
    let (view, cx) = search_fixture(cx);
    let before = cx.debug_bounds("search-preview-0-0").unwrap();
    let hit = cx.debug_bounds("search-preview-0-1").unwrap();
    let after = cx.debug_bounds("search-preview-0-2").unwrap();
    assert!(before.center().y < hit.center().y && hit.center().y < after.center().y);

    let toggle = cx.debug_bounds("search-filters-toggle").unwrap();
    cx.simulate_click(toggle.center(), Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    view.update(cx, |view, _| {
        assert!(view.message_search.filters_open);
        let Some(crate::home::Fetch::Ready(results)) = &view.message_search.search else {
            panic!("opening filters discarded the search results");
        };
        assert_eq!(results.messages[0].message.id, "0");
    });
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
    // the preview scales in over 200ms of real time; until then the buttons are not where they will end up
    std::thread::sleep(std::time::Duration::from_millis(250));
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

#[gpui::test]
fn attachment_preview_composer_wraps_long_text_inside_its_column(cx: &mut TestAppContext) {
    let (view, cx) = search_fixture(cx);
    // the window of the report: a pasted picture, then a long message typed under it
    cx.simulate_resize(size(px(1283.0), px(775.0)));
    view.update(cx, |view, cx| {
        view.composer_attachments.insert("qa-lobby".into(), vec![std::path::PathBuf::from("pasted.png")]);
        view.message_ui.attachment_preview = Some(("qa-lobby".into(), 0));
        cx.notify();
    });
    cx.update(|window, cx| {
        window.draw(cx).clear();
        view.update(cx, |view, cx| view.composer.read(cx).focus(window));
        window.draw(cx).clear();
    });
    for word in "bu sorun uzun zamandır devam ediyor çokça çözüm denedik ama hiçbiri işe yaramadı ".repeat(3).split_inclusive(' ') {
        cx.simulate_input(word);
        cx.update(|window, cx| window.draw(cx).clear());
    }
    let composer = cx.debug_bounds("composer-box").unwrap();
    let text = view.update(cx, |view, cx| view.composer.read(cx).drawn_text_bounds()).unwrap();
    assert!(composer.size.width <= px(768.5), "composer is {:?} wide", composer.size.width);
    assert!(text.right() <= composer.right(), "text {text:?} runs past the composer {composer:?}");
    assert!(text.size.height >= px(40.0), "text did not wrap: {text:?}");
}
