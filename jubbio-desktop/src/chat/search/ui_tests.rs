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
        // Catch a stale READY or missing channel permission at the fixture
        // boundary, before debugging selectors on an intentionally hidden row.
        let Some(crate::home::Fetch::Ready(results)) = &view.message_search.search else {
            panic!("missing search fixture");
        };
        assert!(view.search_row_allowed(&results.messages[0].message));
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
    cx.simulate_mouse_up(text.origin + point(px(30.0), px(32.0)), MouseButton::Left, Modifiers::none());
    let expected = view.update(cx, |view, _| {
        let selection = &view.message_ui.selection;
        assert_eq!(selection.key, "119");
        assert!(selection.selected().starts_with("Mesaj 119"));
        assert!(selection.selected().chars().count() > 40);
        selection.selected().to_owned()
    });
    cx.simulate_keystrokes("secondary-c");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some(expected.as_str()));
}

#[gpui::test]
fn chat_input_shortcuts_route_to_the_focused_field_or_the_visible_composer(cx: &mut TestAppContext) {
    let (view, cx) = search_fixture(cx);
    cx.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string("ara".into())));
    cx.simulate_keystrokes("secondary-a secondary-v");
    view.update(cx, |view, cx| {
        assert_eq!(view.message_search.search_input.read(cx).text(), "ara");
        assert!(view.composer.read(cx).text().is_empty());
    });
    cx.update(|window, cx| {
        view.update(cx, |view, _| window.focus(&view.focus_handle));
        window.draw(cx).clear();
    });
    cx.simulate_keystrokes("shift-a b");
    view.update(cx, |view, cx| assert_eq!(view.composer.read(cx).text(), "Ab"));
    cx.update(|window, cx| {
        view.update(cx, |view, _| window.focus(&view.focus_handle));
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("ş\r\nç".into()));
        window.draw(cx).clear();
    });
    cx.simulate_keystrokes("secondary-v secondary-a secondary-c");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("Abş\nç"));
    cx.update(|window, cx| {
        view.update(cx, |view, _| window.focus(&view.focus_handle));
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("before".into()));
        window.draw(cx).clear();
    });
    cx.simulate_keystrokes("secondary-c");
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("Abş\nç"));
}

#[gpui::test]
fn chat_paste_image_without_focus_opens_preview_and_routes_caption(cx: &mut TestAppContext) {
    let (view, cx) = search_fixture(cx);
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(2, 2).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, png.into_inner());
    cx.update(|window, cx| {
        view.update(cx, |view, _| window.focus(&view.focus_handle));
        cx.write_to_clipboard(gpui::ClipboardItem::new_image(&image));
        window.draw(cx).clear();
    });
    cx.simulate_keystrokes("secondary-v");
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        assert!(view.preview_open_for("qa-lobby"));
        assert_eq!(view.composer_attachments["qa-lobby"].len(), 1);
        assert!(view.composer.read(cx).text().is_empty());
    });
    cx.update(|window, cx| {
        view.update(cx, |view, _| window.focus(&view.focus_handle));
        window.draw(cx).clear();
    });
    cx.simulate_keystrokes("a");
    cx.update(|window, cx| {
        view.update(cx, |view, _| window.focus(&view.focus_handle));
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("çıklama".into()));
        window.draw(cx).clear();
    });
    cx.simulate_keystrokes("secondary-v");
    view.update(cx, |view, cx| assert_eq!(view.composer.read(cx).text(), "açıklama"));
}

#[gpui::test]
fn middle_click_scrolls_the_chat_in_both_directions_until_cancelled(cx: &mut TestAppContext) {
    let (view, cx) = search_fixture(cx);
    let list = view.update(cx, |view, _| view.server.as_ref().unwrap().messages_list.clone());
    list.scroll_to_bottom();
    cx.update(|window, cx| window.draw(cx).clear());
    let origin = list.viewport_bounds().center();
    let above = origin - point(px(0.), px(130.));
    let below = origin + point(px(0.), px(170.));
    let middle_click = |cx: &mut VisualTestContext| {
        cx.simulate_mouse_move(origin, None, Modifiers::none());
        cx.simulate_mouse_down(origin, MouseButton::Middle, Modifiers::none());
        cx.simulate_mouse_up(origin, MouseButton::Middle, Modifiers::none());
    };
    let frame = |cx: &mut VisualTestContext| {
        std::thread::sleep(std::time::Duration::from_millis(16));
        cx.update(|window, cx| window.draw(cx).clear());
    };
    middle_click(cx);
    cx.simulate_mouse_move(origin - point(px(0.), px(4.)), None, Modifiers::none());
    frame(cx);
    assert!(list.is_at_bottom(px(1.)));
    cx.simulate_mouse_move(above, None, Modifiers::none());
    frame(cx);
    assert!(!list.is_at_bottom(px(1.)), "moving up should leave the bottom");
    let up = list.logical_scroll_top();
    frame(cx);
    let further = list.logical_scroll_top();
    assert!(further.item_ix < up.item_ix || further.offset_in_item < up.offset_in_item);
    cx.simulate_mouse_move(below, None, Modifiers::none());
    frame(cx);
    let down = list.logical_scroll_top();
    assert!(down.item_ix > further.item_ix || down.offset_in_item > further.offset_in_item);
    middle_click(cx);
    cx.simulate_mouse_move(above, None, Modifiers::none());
    frame(cx);
    let stopped = list.logical_scroll_top();
    assert_eq!((down.item_ix, down.offset_in_item), (stopped.item_ix, stopped.offset_in_item));
}

#[gpui::test]
fn middle_click_scrolls_the_chat_panel_under_the_pointer_and_escape_stops_it(cx: &mut TestAppContext) {
    use gpui::{div, prelude::*, ScrollHandle};
    struct Panel(ScrollHandle, ScrollHandle);
    impl Render for Panel {
        fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
            div().id("outer").size_full().overflow_y_scroll().track_scroll(&self.0)
                .child(div().id("inner").w_full().h(px(220.)).overflow_y_scroll().track_scroll(&self.1)
                    .child(div().w_full().h(px(900.))))
                .child(div().w_full().h(px(1000.)))
        }
    }
    let outer = ScrollHandle::new();
    let inner = ScrollHandle::new();
    let (_, cx) = cx.add_window_view(|_, _| Panel(outer.clone(), inner.clone()));
    cx.simulate_resize(size(px(450.), px(400.)));
    cx.update(|window, cx| window.draw(cx).clear());
    let origin = inner.bounds().center();
    cx.simulate_mouse_down(origin, MouseButton::Middle, Modifiers::none());
    cx.simulate_mouse_up(origin, MouseButton::Middle, Modifiers::none());
    cx.simulate_mouse_move(point(origin.x, px(300.)), None, Modifiers::none());
    std::thread::sleep(std::time::Duration::from_millis(16));
    cx.update(|window, cx| window.draw(cx).clear());
    let y = inner.offset().y;
    assert!(y < px(0.));
    assert_eq!(outer.offset().y, px(0.));
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_move(point(origin.x, px(330.)), None, Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    assert_eq!(inner.offset().y, y);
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
fn keyboard_skips_hidden_results_and_cached_hits_stop_opening_after_disconnect(cx: &mut TestAppContext) {
    let (view, cx) = search_fixture(cx);
    view.update(cx, |view, cx| {
        let Some(crate::home::Fetch::Ready(results)) = &mut view.message_search.search else {
            panic!("missing search fixture");
        };
        results.messages[0].message.guild_id = "other-guild".into();
        results.messages[2].message.channel_id = "removed-channel".into();
        results.messages[1].before[0].channel_id = "removed-channel".into();
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("search-result-0").is_none());
    assert!(cx.debug_bounds("search-result-1").is_some());
    assert!(cx.debug_bounds("search-preview-1-0").is_none());
    assert!(cx.debug_bounds("search-preview-1-1").is_some());
    for (key, expected) in [("down", 1), ("down", 3), ("up", 1), ("up", 1)] {
        cx.simulate_keystrokes(key);
        view.read_with(cx, |view, _| assert_eq!(view.message_search.active_result, Some(expected)));
    }
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.realtime.status = crate::gateway::ConnectionStatus::Disconnected;
            view.open_search_result("qa-lobby", "1", window, cx);
            assert!(view.search_visible());
            assert!(view.server.as_ref().unwrap().pagination.highlight.is_none());
            cx.notify();
        });
        window.draw(cx).clear();
    });
    assert!(cx.debug_bounds("search-result-1").is_none());
    cx.simulate_keystrokes("down");
    view.read_with(cx, |view, _| assert!(view.message_search.active_result.is_none()));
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
