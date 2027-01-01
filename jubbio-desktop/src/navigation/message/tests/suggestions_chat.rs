//! Real GPUI frames with the navigation fixture's disposable loopback session.
//! No file chooser, clipboard, persistent preference write or real image URL is used.
use super::*;

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
}
fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing control {selector}"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    draw(cx);
}
fn enter(cx: &mut VisualTestContext, selector: &'static str, value: &str) {
    click(cx, selector);
    cx.simulate_input(value);
    draw(cx);
}
fn open_dm(view: &Entity<HomeView>, cx: &mut VisualTestContext, group: bool) {
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        if group {
            let dm = &mut view.data_mut().unwrap().dms[0];
            dm.is_group = true;
            dm.name = Some("Studio".into());
            dm.owner_id = Some(1);
            dm.participants = vec![
                crate::app_api::DMParticipant {
                    user_id: 1,
                    username: "bench".into(),
                    ..Default::default()
                },
                dm.participant.take().unwrap(),
            ];
        }
        // Simulate an already connected session. Do not start a real gateway.
        view.realtime.status = crate::gateway::ConnectionStatus::Connected;
        view.open_dm_by_user(0, cx);
    });
    draw(cx);
    draw(cx);
}
fn marker(id: &str, author: i64, text: &str) -> Value {
    json!({"id":id,"author_id":author,"channel_id":"42","type":"default","content":text,
        "author":{"id":author,"username":if author==1{"bench"}else{"friend"}},
        "created_at":"2026-11-29T12:00:00Z"})
}
fn pinned() -> Value {
    let mut row = marker("101", 9, "Road map");
    row["is_pinned"] = json!(true);
    row["pinned_at"] = json!("2026-11-29T12:00:01Z");
    row["pin_expires_at"] = json!("2099-12-30T12:00:00Z");
    row
}
fn history(rows: Vec<Value>) -> (&'static str, Value) {
    ("200 OK", json!({"messages":rows,"page_info":{}}))
}
fn poll(voted: bool) -> Value {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(4, 4, image::Rgb([50, 82, 155]))
        .write_to(&mut bytes, image::ImageFormat::Jpeg)
        .unwrap();
    let data = format!("data:image/jpeg;base64,{}", STANDARD.encode(bytes.into_inner()));
    json!({
        "id":"800","message_id":"100","question":"Day?",
        "answers":[{"id":"7","text":"Mon","position":1,"image_data":data,"image_alt":"Blue square","vote_count":if voted{1}else{0}},
                    {"id":"8","text":"Tue","position":2,"vote_count":0}],
        "is_finalized":false,"is_anonymous":true,"hide_results_until_vote":true,
        "expires_at":"2099-12-30T12:00:00Z","total_votes":if voted{1}else{-1},
        "my_votes":if voted{vec!["7"]}else{vec![]}
    })
}
fn count(server: &MockServer, path: &str) -> usize {
    server.requests.lock().unwrap().iter().filter(|s| *s == path).count()
}

#[gpui::test]
fn account_switch_and_sign_out_reset_voice_note_before_discarding_the_chat(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        let (guild, channel) = view.open_scope().unwrap();
        let attachment = crate::app_api::Attachment {
            id: "9301".into(),
            content_type: "audio/ogg".into(),
            url: "https://127.0.0.1/fixture-only.ogg".into(),
            ..Default::default()
        };
        view.open_rows_mut().unwrap().push(crate::app_api::Message {
            id: "9300".into(),
            author_id: "9".into(),
            channel_id: channel.clone(),
            guild_id: guild.clone().unwrap_or_default(),
            attachments: vec![attachment.clone()],
            ..Default::default()
        });
        // Build and drop the strip in one update. The canvas never paints or starts a player.
        assert!(view.play_message_audio("9300", &attachment, None, cx));
        assert!(view.audio_strip(true, cx).is_some());
        // Both HomeView::begin and sign_out_screen call this before replacing message_ui.
        // Retain the original scope and row so a later route reset cannot mask a missing stop.
        view.reset_account_popovers(cx);
        assert_eq!(view.open_scope(), Some((guild, channel)));
        assert!(view.audio_strip(true, cx).is_none());
        assert_eq!(view.open_rows_mut().unwrap().pop().unwrap().id, "9300");
    });
}

#[gpui::test]
fn search_messages_tab_pages_filters_and_jumps(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/dm/search?content=plan" => {
            let mut outsider = marker("777", 22, "plan");
            outsider["channel_id"] = json!("99");
            (
                "200 OK",
                json!({"messages":[marker("901",1,"plan"),outsider],"next_cursor":"901"}),
            )
        }
        "/api/v1/dm/search?content=plan&cursor=901" => (
            "200 OK",
            json!({"messages":[marker("900",9,"older plan")],"next_cursor":""}),
        ),
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    cx.update(|window, cx| view.update(cx, |view, cx| view.open_start_chat(window, cx)));
    draw(cx);
    click(cx, "dmGlobalSearch.messages");
    cx.simulate_input("plan");
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(350));
    draw(cx);
    assert!(server.saw("/api/v1/dm/search?content=plan"));
    assert!(cx.debug_bounds("jump-hit-901").is_some());
    let avatar = cx.debug_bounds("dm-hit-avatar-901").expect("peer avatar");
    let title = cx.debug_bounds("dm-hit-heading-901").expect("chat title");
    let preview = cx.debug_bounds("dm-hit-body-901").expect("sender and snippet");
    assert!(avatar.size.width > px(0.) && avatar.right() < title.left());
    assert_eq!(preview.left(), title.left());
    assert!(preview.top() >= title.bottom());
    assert!(cx.debug_bounds("jump-hit-777").is_none());
    click(cx, "dm-hit-more");
    assert!(server.saw("/api/v1/dm/search?content=plan&cursor=901"));
    click(cx, "jump-hit-900");
    settle(&view, cx, None, "42");
    assert!(server.saw("/api/v1/dm/42/messages?limit=30&around=900"));
    assert!(cx.debug_bounds("jump-to-latest-message").is_none());
    draw(cx);
    assert!(!server.saw("/api/v1/dm/42/messages?limit=30&after=900"));
}

#[gpui::test]
fn jump_to_a_long_final_page_tracks_physical_scroll_position(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path.contains("/dm/42/messages?") && path.contains("around=900") {
            let rows: Vec<_> = (900..=915).map(|id| {
                marker(&id.to_string(), if id % 2 == 0 { 9 } else { 1 }, "Line one\nLine two\nLine three")
            }).collect();
            return ("200 OK", json!({"messages":rows,"page_info":{"has_prev":false}}));
        }
        response(path)
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    cx.simulate_resize(size(px(1280.), px(720.)));
    open_dm(&view, cx, false);
    view.update(cx, |v, cx| v.jump_to_message("900".into(), cx));
    settle(&view, cx, None, "42");
    draw(cx);
    click(cx, "jump-to-latest-message");
    draw(cx);
    assert!(cx.debug_bounds("message-text-915-0").is_some());
    assert!(cx.debug_bounds("jump-to-latest-message").is_none());
    assert!(!server.saw("/api/v1/dm/42/messages?limit=30&after=915"));
}

#[gpui::test]
fn jump_keeps_a_real_gap_until_the_last_page_arrives(cx: &mut TestAppContext) {
    let mut retry = false;
    let server = MockServer::with_response(move |path| {
        if path.contains("/dm/42/messages?") && path.contains("around=900") {
            return ("200 OK", json!({"messages":[marker("900",9,"Target")],
                "page_info":{"has_prev":true,"has_next":true}}));
        }
        if path.contains("/dm/42/messages?") && path.contains("after=900") {
            // Keep the gap open on the first attempt even if the whole page
            // fits and the test window automatically draws multiple frames.
            if !std::mem::replace(&mut retry, true) {
                return ("503 Service Unavailable", json!({"message":"offline"}));
            }
            return ("200 OK", json!({"messages":[marker("901",9,"Newest")],
                "page_info":{"has_prev":false}}));
        }
        response(path)
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    view.update(cx, |v, cx| v.jump_to_message("900".into(), cx));
    settle(&view, cx, None, "42");
    draw(cx);
    assert!(server.saw("/api/v1/dm/42/messages?limit=30&after=900"));
    assert!(cx.debug_bounds("jump-to-latest-message").is_some());
    assert!(cx.debug_bounds("message-text-901-0").is_none());
    view.update(cx, |v, cx| {
        let pagination = &mut v.dm.as_mut().unwrap().pagination;
        assert!(pagination.around_history && pagination.newer_retry.is_some());
        pagination.newer_retry = None;
        cx.notify();
    });
    draw(cx);
    draw(cx);
    assert!(cx.debug_bounds("message-text-901-0").is_some());
    assert!(cx.debug_bounds("jump-to-latest-message").is_none());
}

#[gpui::test]
fn dm_search_handles_hint_empty_retry_file_and_cancelled_tab(cx: &mut TestAppContext) {
    let mut first = true;
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/dm/search?content=file" if first => {
            first = false;
            // A malformed page must leave the field intact and enable retry.
            ("200 OK", json!({"messages":false}))
        }
        "/api/v1/dm/search?content=file" => {
            let mut hit = marker("742", 1, "");
            hit["filename"] = json!("file.pdf");
            ("200 OK", json!({"messages":[hit],"next_cursor":""}))
        }
        "/api/v1/dm/search?content=files" => ("200 OK", json!({"messages":[],"next_cursor":""})),
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    cx.update(|window, cx| view.update(cx, |view, cx| view.open_start_chat(window, cx)));
    draw(cx);
    click(cx, "dmGlobalSearch.messages");
    cx.simulate_input("f");
    draw(cx);
    assert!(cx.debug_bounds("dm-search-status-dmGlobalSearch.hint").is_some());
    cx.simulate_input("ile");
    draw(cx);
    assert!(cx.debug_bounds("dm-search-status-common.loading").is_some());
    cx.executor().advance_clock(Duration::from_millis(350));
    draw(cx);
    assert!(cx.debug_bounds("dm-search-status-dmGlobalSearch.error").is_some());
    click(cx, "dm-hit-more");
    let hit = cx.debug_bounds("jump-hit-742").expect("file result");
    cx.simulate_mouse_move(hit.center(), None, Modifiers::none());
    draw(cx);
    let name = cx.debug_bounds("dm-hit-heading-742").unwrap();
    let file = cx.debug_bounds("dm-hit-file-742").unwrap();
    assert_eq!(name.left(), file.left());
    assert!(cx.debug_bounds("dm-hit-body-742").is_none());
    assert_eq!(count(&server, "/api/v1/dm/search?content=file"), 2);
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.start_chat.as_ref().unwrap().search.read(cx).focus(window);
    }));
    draw(cx);
    cx.simulate_input("s");
    draw(cx);
    cx.executor().advance_clock(Duration::from_millis(350));
    draw(cx);
    assert!(cx.debug_bounds("dm-search-status-common.noResults").is_some());
    assert!(cx.debug_bounds("jump-hit-742").is_none());
    cx.simulate_input("x");
    draw(cx);
    click(cx, "dmGlobalSearch.chats");
    cx.executor().advance_clock(Duration::from_millis(350));
    draw(cx);
    assert!(!server.saw("/api/v1/dm/search?content=f") && !server.saw("/api/v1/dm/search?content=filesx"));
    assert!(cx.debug_bounds("chat-search-matches").is_none());
}

#[gpui::test]
fn dm_search_long_names_and_scroll_stay_inside_the_dialog_and_reset_on_edit(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/dm/search?content=plan" => {
            let hits: Vec<_> = (1..=19).map(|i| marker(&(640-i).to_string(), 9, "Önümüzdeki hafta için plan hazır.")).collect();
            ("200 OK", json!({"messages":hits, "next_cursor":""}))
        }
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    cx.simulate_resize(size(px(420.), px(600.)));
    cx.update(|window, cx| view.update(cx, |v, cx| {
        v.data_mut().unwrap().dms[0].participant.as_mut().unwrap().display_name = "İpek • Tasarım ekibi ".repeat(18);
        v.open_start_chat(window, cx);
    }));
    draw(cx);
    click(cx, "dmGlobalSearch.messages");
    cx.simulate_input("plan");
    cx.executor().advance_clock(Duration::from_millis(350));
    draw(cx);
    let list = cx.debug_bounds("chat-search-matches").unwrap();
    let title = cx.debug_bounds("dm-hit-heading-639").unwrap();
    let body = cx.debug_bounds("dm-hit-body-639").unwrap();
    assert_eq!(title.left(), body.left());
    assert!(title.right() <= list.right() && body.right() <= list.right());
    assert!(title.bottom() <= body.top() && title.size.height <= px(24.));
    let scroll = view.update(cx, |v, _| v.dm_search_test_scroll());
    assert!(scroll.max_offset().height > px(64.));
    cx.simulate_mouse_move(list.center(), None, Modifiers::none());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: list.center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(-96.))),
        ..Default::default()
    });
    draw(cx);
    assert!(scroll.offset().y < px(0.));
    cx.simulate_input("x");
    draw(cx);
    assert_eq!(view.update(cx, |v, _| v.dm_search_test_scroll()).offset().y, px(0.));
    assert!(cx.debug_bounds("jump-hit-639").is_none());
}

#[gpui::test]
fn dm_search_shows_group_hits_on_narrow_screens_and_excludes_self_only_channels(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/dm/search?content=plan" => {
            let mut stale = marker("888", 1, "plan");
            stale["channel_id"] = json!("75");
            ("200 OK", json!({"messages":[marker("802",9,"plan"),marker("803",1,"plan"),stale],"next_cursor":""}))
        }
        "/api/v1/dm/42/messages?limit=30&around=803" => history(vec![marker("803", 1, "plan")]),
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    cx.simulate_resize(size(px(372.), px(548.)));
    cx.update(|window, cx| view.update(cx, |view, cx| {
        view.data_mut().unwrap().dms.push(crate::app_api::DMChannel {
            channel_id: "75".into(),
            participant: Some(crate::app_api::DMParticipant {user_id:1,..Default::default()}),
            ..Default::default()
        });
        view.open_start_chat(window, cx);
    }));
    draw(cx);
    click(cx, "dmGlobalSearch.messages");
    cx.simulate_input("plan");
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(350));
    draw(cx);
    assert!(cx.debug_bounds("jump-hit-888").is_none());
    for (head, body) in [("dm-hit-heading-802", "dm-hit-body-802"), ("dm-hit-heading-803", "dm-hit-body-803")] {
        let heading = cx.debug_bounds(head).unwrap();
        let body = cx.debug_bounds(body).unwrap();
        assert_eq!(heading.left(), body.left());
        assert!(body.right() <= px(372.) && body.size.width > px(0.));
    }
    click(cx, "jump-hit-803");
    draw(cx);
    assert!(server.saw("/api/v1/dm/42/messages?limit=30&around=803"));
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), Some((None, "42".into())));
        let selected = view.dm.as_ref().unwrap().pagination.highlight.as_ref().map(|(id, _)| id.as_str());
        assert_eq!(selected, Some("803"));
        assert!(view.open_rows().unwrap().iter().any(|m| m.id == "803" && m.channel_id == "42"));
    });
}

#[gpui::test]
fn custom_pin_dialog_rejects_overflow_and_sends_the_selected_unit(cx: &mut TestAppContext) {
    let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let received = sent.clone();
    let server = MockServer::with_request(move |path, body| match path {
        "/api/v1/dm/42/messages?limit=30" => history(vec![marker("101", 9, "Road map")]),
        "/api/v1/dm/42/messages/101/pin" => {
            received.lock().unwrap().push(body);
            ("200 OK", pinned())
        }
        "/api/v1/dm/42/messages/pinned" => ("200 OK", json!([])),
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    for cancel in [true, false] {
        view.update(cx, |view, cx| {
            let row = view.open_rows().unwrap()[0].clone();
            view.set_message_pin(&row, true, cx);
        });
        draw(cx);
        click(cx, "pin-duration-6");
        assert!(cx.debug_bounds("custom-pin-amount").is_some());
        if cancel {
            click(cx, "custom-pin-cancel");
            assert!(cx.debug_bounds("custom-pin-amount").is_none());
            assert!(sent.lock().unwrap().is_empty());
        }
    }
    // The focused field defaults to 30. 3000 days is invalid, 3000 hours is valid.
    cx.simulate_input("00");
    draw(cx);
    click(cx, "custom-pin-unit-2");
    click(cx, "custom-pin-submit");
    assert!(sent.lock().unwrap().is_empty());
    click(cx, "custom-pin-unit-1");
    click(cx, "custom-pin-submit");
    assert_eq!(*sent.lock().unwrap(), vec![json!({"duration_seconds": 10_800_000})]);
    assert!(cx.debug_bounds("custom-pin-amount").is_none());
}

#[gpui::test]
fn dm_duration_opens_then_pin_strip_reveals_original(cx: &mut TestAppContext) {
    let mut active = false;
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/dm/42/messages?limit=30" => history(vec![marker("101", 9, "Road map")]),
        "/api/v1/dm/42/messages/101/pin" => {
            active = true;
            ("200 OK", pinned())
        }
        "/api/v1/dm/42/messages/pinned" => ("200 OK", if active { json!([pinned()]) } else { json!([]) }),
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    assert!(cx.debug_bounds("latest-pin").is_none());
    view.update(cx, |view, cx| {
        let row = view.open_rows().unwrap()[0].clone();
        view.set_message_pin(&row, true, cx);
    });
    draw(cx);
    assert!(cx.debug_bounds("pin-duration-0").is_some());
    assert!(cx.debug_bounds("pin-duration-2").is_some());
    click(cx, "pin-duration-2");
    assert!(server.saw("/api/v1/dm/42/messages/101/pin"));
    assert!(count(&server, "/api/v1/dm/42/messages/pinned") >= 2);
    click(cx, "latest-pin");
    view.update(cx, |view, _| {
        let row = &view.open_rows().unwrap()[0];
        assert!(row.is_pinned && row.pin_expires_at.is_some());
        assert_eq!(row.content, "Road map");
        assert_eq!(
            view.dm
                .as_ref()
                .unwrap()
                .pagination
                .highlight
                .as_ref()
                .map(|h| h.0.as_str()),
            Some("101")
        );
    });
}

#[gpui::test]
fn illustrated_poll_creator_keeps_picture_description_and_answer_together(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    view.update(cx, |view, cx| view.composer_attachment_picked("poll", cx));
    draw(cx);
    enter(cx, "poll-question-input", "Where?");
    enter(cx, "poll-answer-input-0", "Park");
    enter(cx, "poll-answer-input-1", "Cafe");
    let data = poll(false)["answers"][0]["image_data"].as_str().unwrap().to_owned();
    view.update(cx, |view, cx| view.supply_poll_picture_for_test(0, Some(data.clone()), cx));
    draw(cx);
    let photo = cx.debug_bounds("poll-image-0").unwrap();
    let label = cx.debug_bounds("poll-answer-input-0").unwrap();
    let alt = cx.debug_bounds("poll-image-alt-0").unwrap();
    let next = cx.debug_bounds("poll-option-1").unwrap();
    assert!(photo.size.width >= px(90.) && photo.size.height >= px(60.));
    assert!(photo.right() < label.left() && label.left() == alt.left());
    assert!(label.bottom() <= alt.top() && alt.bottom() < next.top());
    click(cx, "poll-submit-area");
    assert!(!server.saw("/api/v1/messages/dm/42"));
    enter(cx, "poll-image-alt-0", "Map of park");
    click(cx, "poll-add-option");
    assert!(cx.debug_bounds("poll-answer-input-2").is_some());
    click(cx, "poll-remove-1");
    assert!(cx.debug_bounds("poll-answer-input-2").is_none());
    assert!(cx.debug_bounds("poll-image-alt-0").is_some());
    enter(cx, "poll-answer-input-1", "Cinema");
    view.update(cx, |view, cx| view.supply_poll_picture_for_test(0, Some(data), cx));
    draw(cx);
    click(cx, "poll-submit-area");
    assert!(!server.saw("/api/v1/messages/dm/42"), "new picture needs a new description");
    cx.simulate_resize(size(px(372.), px(548.)));
    draw(cx);
    let dialog = cx.debug_bounds("dialog-card").unwrap();
    let submit = cx.debug_bounds("poll-submit-area").unwrap();
    let preview = cx.debug_bounds("poll-image-0").unwrap();
    let alt = cx.debug_bounds("poll-image-alt-0").unwrap();
    assert!(submit.bottom() <= dialog.bottom() && submit.right() <= dialog.right());
    assert!(preview.right() < alt.left() && alt.right() <= dialog.right() && alt.size.width > px(120.));
    click(cx, "poll-remove-image-0");
    assert!(cx.debug_bounds("poll-image-alt-0").is_none());
    assert!(cx.debug_bounds("poll-answer-input-0").is_some());
    click(cx, "poll-cancel");
    assert!(cx.debug_bounds("poll-question-input").is_none());
}

fn illustrated_results() -> Value {
    let mut data = poll(true);
    let photo = data["answers"][0]["image_data"].clone();
    let answers: Vec<_> = ["Forest", "Cinema", "Library", "Lodge"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| json!({
            "id": (7 + i).to_string(), "text": name, "image_data": photo, "image_alt": name,
            "position": i, "vote_count": 4 - i
        }))
        .collect();
    data["answers"] = Value::Array(answers);
    data["total_votes"] = json!(10);
    data["allow_multiselect"] = json!(true);
    data
}

#[gpui::test]
fn illustrated_poll_tiles_show_true_vote_share_and_finished_ties(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/dm/42/messages?limit=30" => {
            let mut message = marker("100", 1, "");
            message["poll"] = illustrated_results();
            history(vec![message])
        }
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    let a = cx.debug_bounds("poll-answer-100-7").expect("first tile");
    let b = cx.debug_bounds("poll-answer-100-8").expect("second tile");
    let c = cx.debug_bounds("poll-answer-100-9").expect("third tile");
    assert!(a.left() < b.left() && a.top() == b.top() && a.right() < b.left(), "{a:?} {b:?}");
    assert!(c.top() > a.bottom() && c.left() == a.left(), "{a:?} {c:?}");
    let image = cx.debug_bounds("poll-alt-7").expect("thumbnail and alt");
    let mark = cx.debug_bounds("poll-mark-100-7").unwrap();
    assert!(image.size.width > px(130.) && image.size.height >= px(90.));
    assert!(image.contains(&mark.center()));
    let track = cx.debug_bounds("poll-track-100-7").expect("result track");
    let fill = cx.debug_bounds("poll-fill-100-7").expect("40 percent bar");
    assert!(track.size.width > px(100.) && (f32::from(fill.size.width) / f32::from(track.size.width) - 0.4).abs() < 0.01);
    assert!(cx.debug_bounds("poll-show-voters-100").is_none());
    assert!(cx.debug_bounds("poll-end-100").is_some());

    let mut tied = illustrated_results();
    tied["answers"][1]["vote_count"] = json!(4);
    tied["answers"][2]["vote_count"] = json!(1);
    tied["is_finalized"] = json!(true);
    tied["my_votes"] = json!(["7"]);
    assert!(cx.debug_bounds("poll-ended").is_none());
    view.update(cx, |view, cx| view.receive_poll("100", Ok(tied), cx));
    draw(cx);
    assert!(cx.debug_bounds("poll-end-100").is_none());
    assert!(cx.debug_bounds("poll-winner-100-7").is_some() && cx.debug_bounds("poll-winner-100-8").is_some());
    assert!(cx.debug_bounds("poll-winner-100-9").is_none());
    // Only the vote given stays marked. An empty circle would still invite one.
    assert!(cx.debug_bounds("poll-ended").is_some() && cx.debug_bounds("poll-mark-100-7").is_some());
    assert!(cx.debug_bounds("poll-mark-100-8").is_none() && cx.debug_bounds("poll-mark-100-9").is_none());
    click(cx, "poll-answer-100-8");
    assert!(!server.saw("/api/v1/dm/42/polls/100/answers/8"));
}

#[gpui::test]
fn group_poll_photo_retry_keeps_previous_pair_and_sends_once(cx: &mut TestAppContext) {
    let sent = Arc::new(Mutex::new(Vec::new()));
    let capture = sent.clone();
    let server = MockServer::with_request(move |path, body| {
        if path != "/api/v1/messages/dm/42" { return response(path); }
        capture.lock().unwrap().push(body);
        let mut row = marker("100", 1, "");
        row["type"] = json!("poll");
        row["poll"] = poll(false);
        ("201 Created", row)
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    view.update(cx, |v, cx| v.composer_attachment_picked("poll", cx));
    draw(cx);
    enter(cx, "poll-question-input", "When?");
    enter(cx, "poll-answer-input-0", "Monday");
    enter(cx, "poll-answer-input-1", "Tuesday");
    let data = poll(true)["answers"][0]["image_data"].as_str().unwrap().to_owned();
    view.update(cx, |v, cx| v.supply_poll_picture_for_test(1, Some(data.clone()), cx));
    draw(cx);
    enter(cx, "poll-image-alt-1", "Blue sky");
    view.update(cx, |v, cx| v.supply_poll_picture_for_test(1, None, cx));
    draw(cx);
    assert!(cx.debug_bounds("poll-image-error-1").is_some());
    assert!(sent.lock().unwrap().is_empty());
    click(cx, "poll-submit-area");
    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["poll"]["answers"], json!([
        {"text":"Monday"}, {"text":"Tuesday", "image_data":data, "image_alt":"Blue sky"}
    ]));
    assert!(sent[0]["poll"].get("allowed_role_ids").is_none());
}

fn public_group_poll() -> Value {
    let mut data = poll(true);
    data["is_anonymous"] = json!(false);
    data["hide_results_until_vote"] = json!(false);
    data["answers"][0]["vote_count"] = json!(2);
    data["total_votes"] = json!(2);
    data
}

fn group_poll_history() -> (&'static str, Value) {
    let mut row = marker("100", 1, "");
    row["type"] = json!("poll");
    row["poll"] = public_group_poll();
    history(vec![row])
}

#[gpui::test]
fn group_poll_voters_switch_answers_and_recheck_denied_membership(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/dm/42/messages?limit=30" => group_poll_history(),
        "/api/v1/dm/42/polls/100/answers/7/voters?limit=25&offset=0" => ("200 OK",
            json!({"voters":[{"user_id":1,"username":"one"}],"total":2})),
        "/api/v1/dm/42/polls/100/answers/7/voters?limit=25&offset=1" => ("200 OK",
            json!({"voters":[{"user_id":1,"username":"one"},{"user_id":9,"username":"two"}],"total":2})),
        "/api/v1/dm/42/polls/100/answers/8/voters?limit=25&offset=0" => ("403 Forbidden", json!({})),
        "/api/v1/dm/42/polls/100" => ("403 Forbidden", json!({})),
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    click(cx, "poll-show-voters-100");
    assert!(cx.debug_bounds("poll-voter-1").is_some());
    click(cx, "poll-voters-more");
    assert!(cx.debug_bounds("poll-voter-9").is_some());
    assert!(cx.debug_bounds("poll-voters-more").is_none());
    click(cx, "poll-voters-answer-8");
    assert!(server.saw("/api/v1/dm/42/polls/100"));
    assert!(cx.debug_bounds("poll-voter-1").is_none());
    assert!(cx.debug_bounds("poll-card-100").is_none());
}

#[gpui::test]
fn group_poll_author_confirms_end_and_retains_image_and_winner(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/dm/42/messages?limit=30" => group_poll_history(),
        "/api/v1/dm/42/polls/100/end" => {
            let mut data = public_group_poll();
            data["is_finalized"] = json!(true);
            ("200 OK", data)
        }
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    click(cx, "poll-end-100");
    assert!(!server.saw("/api/v1/dm/42/polls/100/end"));
    click(cx, "poll-end-confirm");
    assert_eq!(count(&server, "/api/v1/dm/42/polls/100/end"), 1);
    assert!(cx.debug_bounds("poll-end-100").is_none());
    assert!(cx.debug_bounds("poll-alt-7").is_some());
    assert!(cx.debug_bounds("poll-winner-100-7").is_some());
}

#[gpui::test]
fn group_poll_forbidden_unvote_checks_if_poll_was_closed(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/dm/42/messages?limit=30" => group_poll_history(),
        "/api/v1/dm/42/polls/100/answers/7/vote" => ("403 Forbidden", json!({})),
        "/api/v1/dm/42/polls/100" => {
            let mut data = public_group_poll();
            data["is_finalized"] = json!(true);
            ("200 OK", data)
        }
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    click(cx, "poll-answer-100-7");
    assert!(server.saw("/api/v1/dm/42/polls/100/answers/7/vote"));
    assert!(server.saw("/api/v1/dm/42/polls/100"));
    assert!(cx.debug_bounds("poll-winner-100-7").is_some());
    assert!(cx.debug_bounds("poll-end-100").is_none());
}

#[gpui::test]
fn group_poll_recovers_votes_already_changed_from_another_device(cx: &mut TestAppContext) {
    let mut selected = true;
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/dm/42/messages?limit=30" => group_poll_history(),
        "/api/v1/dm/42/polls/100/answers/7/vote" => {
            selected = false;
            ("404 Not Found", json!({}))
        }
        "/api/v1/dm/42/polls/100/answers/7" => {
            selected = true;
            ("409 Conflict", json!({}))
        }
        "/api/v1/dm/42/polls/100" => {
            let mut data = public_group_poll();
            if !selected {
                data["my_votes"] = json!([]);
                data["answers"][0]["vote_count"] = json!(1);
                data["total_votes"] = json!(1);
            }
            ("200 OK", data)
        }
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    for expected in [json!([]), json!(["7"])] {
        click(cx, "poll-answer-100-7");
        assert!(cx.debug_bounds("poll-card-100").is_some());
        view.update(cx, |view, _| {
            let row = view.open_rows().unwrap().iter().find(|row| row.id == "100").unwrap();
            assert_eq!(row.poll.as_ref().unwrap()["my_votes"], expected);
        });
    }
    assert_eq!(count(&server, "/api/v1/dm/42/polls/100"), 2);
}

#[gpui::test]
fn group_poll_creation_live_vote_and_membership_denial(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/messages/dm/42" => {
            let mut row = marker("100", 1, "");
            row["type"] = json!("poll");
            row["poll"] = poll(false);
            ("201 Created", row)
        }
        "/api/v1/dm/42/polls/100/answers/7" => ("200 OK", poll(true)),
        "/api/v1/dm/42/polls/100" => ("403 Forbidden", json!({})),
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    view.update(cx, |view, cx| view.composer_attachment_picked("poll", cx));
    draw(cx);
    assert!(cx.debug_bounds("poll-image-0").is_some());
    enter(cx, "poll-question-input", "Day?");
    enter(cx, "poll-answer-input-0", "Mon");
    enter(cx, "poll-answer-input-1", "Tue");
    click(cx, "poll-submit-area");
    assert!(server.saw("/api/v1/messages/dm/42"));
    assert!(cx.debug_bounds("poll-question-input").is_none());
    let thumbnail = cx.debug_bounds("poll-alt-7").expect("picture in a mixed poll");
    let second = cx.debug_bounds("poll-answer-100-8").unwrap();
    assert!(thumbnail.bottom() < second.top());
    assert!(cx.debug_bounds("poll-track-100-7").is_none());
    click(cx, "poll-answer-100-7");
    assert!(server.saw("/api/v1/dm/42/polls/100/answers/7"));
    view.update(cx, |view, cx| {
        let row = view
            .open_rows()
            .unwrap()
            .iter()
            .find(|message| message.id == "100")
            .unwrap();
        assert_eq!(row.poll.as_ref().unwrap()["my_votes"], json!(["7"]));
        assert!(!view.poll_voters_allowed(row));
        view.group_poll_changed(&json!({"channel_id":"42","message_id":"100"}), cx);
    });
    draw(cx);
    assert!(server.saw("/api/v1/dm/42/polls/100"));
    assert!(cx.debug_bounds("poll-answer-100-7").is_none());
    assert!(cx.debug_bounds("poll-alt-7").is_none());
}

#[cfg(debug_assertions)]
#[gpui::test]
fn dm_offline_gallery_focus_is_limited_to_the_original_synthetic_session(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |v, cx| {
        let account = v.data().unwrap().session.clone();
        v.bench_start("dm-settings".into(), cx);
        v.sync_conversation(false, cx);
        assert!(v.conversation_receipts_enabled("42"));
        assert!(v.close_conversation_dialog(cx));
        // Keeping the bench identity while swapping to an actual API session
        // cannot keep the synthetic settings or the offscreen focus exception.
        v.data_mut().unwrap().session = account;
        v.sync_conversation(false, cx);
        assert!(!v.conversation_receipts_enabled("42"));
        v.bench = None;
    });
    assert!(!server.saw("/api/v1/dm/42/preferences"));
}

#[gpui::test]
fn blocked_users_include_new_local_blocks_before_the_gateway_echo(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |v, cx| {
        v.stores.blocked_users.insert("9".into(), json!({"user_id":9}));
        v.stores.blocked_users.insert("11".into(), json!({"id":"11","username":"deniz","display_name":"Deniz ".repeat(20)}));
        v.open_settings(cx);
        v.settings_select_tab(crate::user_settings::Tab::BlockedUsers, cx);
    });
    draw(cx);
    draw(cx);
    let optimistic = cx.debug_bounds("unblock-9").unwrap();
    let confirmed = cx.debug_bounds("unblock-11").unwrap();
    assert_eq!(optimistic.right(), confirmed.right());
    click(cx, "blocked-search");
    cx.simulate_input("@friend");
    draw(cx);
    assert!(cx.debug_bounds("unblock-9").is_some());
    assert!(cx.debug_bounds("unblock-11").is_none());
    view.update(cx, |v, cx| assert!(v.settings_escape(cx)));
    draw(cx);
    assert!(cx.debug_bounds("blocked-search-clear").is_none());
    assert!(cx.debug_bounds("unblock-11").is_some());
}

#[gpui::test]
fn small_dm_tooltips_cover_the_whole_icon_and_switch_without_a_gap(cx: &mut TestAppContext) {
    use crate::rest::services::dm::notifications::DMNotificationSettings;
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    cx.simulate_window_hover(true);
    for (level, muted, calls, label) in [
        (1, false, false, "dm-status-42-dm.mentionsAndRepliesTooltip"),
        (2, false, false, "dm-status-42-dm.messageNotificationsOff"),
        (0, true, false, "dm-status-42-dm.conversationMuted"),
        (0, false, true, "dm-status-42-dm.callsMuted"),
    ] {
        view.update(cx, |view, cx| {
            let dm = &mut view.data_mut().unwrap().dms[0];
            dm.notification_settings = Some(DMNotificationSettings {
                notification_level: level, muted, calls_muted: calls, ..Default::default()
            });
            dm.pinned_at = Some("2026-11-01T00:00:00Z".into());
            view.invalidate_dm_sidebar(cx);
            cx.notify();
        });
        // The sidebar is a cached AnyView. Read its selectors on a fresh
        // frame, before pointer movement replays the cached paint commands.
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear();
        });
        let icons = [label, "dm-status-42-dm.conversationPinned"].map(|key| {
            (key, cx.debug_bounds(key).unwrap_or_else(|| panic!("missing {key}")))
        });
        for (key, bounds) in icons {
            for point in [
                bounds.origin + gpui::point(px(1.), px(1.)),
                bounds.center(),
                gpui::point(bounds.right() - px(1.), bounds.bottom() - px(1.)),
            ] {
                cx.simulate_mouse_move(point, None, Modifiers::none());
                draw(cx);
                assert!(jubbio_ui::tooltip::is_active(&key.into()), "{key} at {point:?}");
                cx.update(|window, _| assert!(jubbio_ui::tooltip::layer(window).is_some()));
            }
        }
        cx.simulate_mouse_move(gpui::point(px(500.), px(420.)), None, Modifiers::none());
        draw(cx);
        assert!(!jubbio_ui::tooltip::is_active(&"dm-status-42-dm.conversationPinned".into()));
    }
    for key in ["feedback-button", "inbox-button"] {
        let bounds = cx.debug_bounds(key).unwrap();
        cx.simulate_mouse_move(bounds.center(), None, Modifiers::none());
        draw(cx);
        assert!(jubbio_ui::tooltip::is_active(&key.into()), "title bar {key}");
        cx.update(|window, _| assert!(jubbio_ui::tooltip::layer(window).is_some()));
    }
}

#[gpui::test]
fn dm_notification_button_opens_the_current_chat_menu(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    let bell = cx.debug_bounds("dm-header-notifications").unwrap();
    let preferences = cx.debug_bounds("conversation-settings").unwrap();
    assert_eq!(bell.size, size(px(32.), px(32.)));
    assert!(bell.left() >= preferences.right());
    cx.update(|window, _| window.activate_window());
    cx.simulate_window_hover(true);
    cx.simulate_mouse_move(bell.center(), None, Modifiers::none());
    draw(cx);
    assert!(jubbio_ui::tooltip::is_active(&"dm-header-notifications".into()));
    cx.update(|window, _| assert!(jubbio_ui::tooltip::layer(window).is_some()));
    cx.simulate_window_hover(false);
    draw(cx);
    assert!(!jubbio_ui::tooltip::is_active(&"dm-header-notifications".into()));
    cx.simulate_window_hover(true);
    click(cx, "dm-header-notifications");
    view.update(cx, |v, _| {
        assert!(v.dm_card_menu_open("42"));
        assert!(!v.dm_card_menu_open("43"));
    });
}

#[gpui::test]
fn pair_preferences_photo_confirmation_and_disconnect(cx: &mut TestAppContext) {
    let mut enabled = false;
    let mut advanced = false;
    let server = MockServer::with_request(move |path, body| match path {
        "/api/v1/dm/42/messages?limit=30" => {
            let mut photo = marker("104", 9, "📷 ①");
            photo["flags"] = json!(1 << 24);
            photo.as_object_mut().unwrap().remove("author_id");
            history(vec![marker("102", 1, "Status"), marker("103", 1, "Follow-up"), photo])
        }
        "/api/v1/dm/42/preferences" => {
            if let Some(next) = body["enabled"].as_bool() {
                enabled = next;
            } else if enabled {
                advanced = true;
            }
            let read = if advanced { "103" } else { "102" };
            ("200 OK", json!({"enabled":enabled,"mutual":enabled,"theme":"ocean","read_through":read}))
        }
        "/api/v1/dm/42/photos/104/open" => ("410 Gone", json!({})),
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    assert!(cx.debug_bounds("receipt-conversation.read-102").is_none());
    view.update(cx, |view, cx| view.composer_attachment_picked("poll", cx));
    draw(cx);
    assert!(cx.debug_bounds("poll-question-input").is_none());
    assert!(cx.debug_bounds("dm-wallpaper-ocean").is_some());
    assert!(cx.debug_bounds("dm-header-notifications").is_some());
    click(cx, "conversation-settings");
    assert!(cx.debug_bounds("theme-ocean").is_some());
    click(cx, "receipt-switch");
    // Use the shared dialog close button at the top trailing corner.
    let panel = cx.debug_bounds("dialog-card").unwrap();
    cx.simulate_click(gpui::point(panel.right() - px(30.), panel.top() + px(30.)), Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("theme-ocean").is_none());
    assert_eq!(count(&server, "/api/v1/dm/42/preferences"), 3);
    let clock = cx.debug_bounds("message-clock-102").unwrap();
    let checks = cx.debug_bounds("receipt-conversation.read-102").unwrap();
    assert!(checks.left() >= clock.right() && checks.left() <= clock.right() + px(4.));
    assert_eq!(checks.center().y, clock.center().y);
    assert_eq!(checks.size, size(px(16.), px(16.)));
    let follow_up = cx.debug_bounds("message-body-103").unwrap();
    let delivered = cx.debug_bounds("receipt-conversation.delivered-103").unwrap();
    assert!(delivered.left() > follow_up.left() && delivered.right() <= follow_up.right());
    assert_eq!(delivered.center().y, follow_up.center().y);
    assert!(cx.debug_bounds("receipt-conversation.delivered-104").is_none());
    cx.simulate_mouse_move(checks.center(), None, Modifiers::none());
    draw(cx);
    let toolbar = crate::ui::anchor::bounds("message-toolbar-bounds-102").unwrap();
    assert!(toolbar.bottom() <= checks.top() || toolbar.top() >= checks.bottom());
    cx.simulate_mouse_move(gpui::point(px(2.), px(2.)), None, Modifiers::none());
    draw(cx);
    // A receipt event advances the watermark without waiting for the 12-second refresh.
    for (channel, expected) in [("99", 3), ("42", 4)] {
        view.update(cx, |view, cx| {
            view.apply(vec![crate::gateway::GatewayEvent::Dispatch {
                event_type: "dm_receipt_update".into(), data: json!({"channel_id":channel}),
            }], cx);
        });
        draw(cx);
        assert_eq!(count(&server, "/api/v1/dm/42/preferences"), expected);
    }
    assert!(cx.debug_bounds("receipt-conversation.read-103").is_some());
    assert!(cx.debug_bounds("receipt-conversation.delivered-103").is_none());
    click(cx, "one-time-104");
    assert!(!server.saw("/api/v1/dm/42/photos/104/open"));
    click(cx, "private-open");
    assert_eq!(count(&server, "/api/v1/dm/42/photos/104/open"), 1);
    click(cx, "one-time-104");
    assert!(cx.debug_bounds("private-open").is_none());
    assert!(cx.debug_bounds("one-time-opened-104").is_some());
    view.update(cx, |view, _| {
        assert!(view.open_rows().unwrap().iter().any(|m| m.id == "104" && m.view_once_opened));
    });
    view.update(cx, |view, cx| {
        view.apply(
            vec![crate::gateway::GatewayEvent::Status(
                crate::gateway::ConnectionStatus::Disconnected,
            )],
            cx,
        );
    });
    draw(cx);
    // The web keeps the background and the settings button while it reconnects.
    assert!(cx.debug_bounds("conversation-settings").is_some());
    assert!(cx.debug_bounds("dm-wallpaper-ocean").is_some());
    assert_eq!(count(&server, "/api/v1/dm/42/photos/104/open"), 1);
}

/// Another window in front (a media view, for one) or a refresh that failed leaves the chat as it is.
#[gpui::test]
fn pair_settings_survive_focus_loss_and_a_failed_refresh(cx: &mut TestAppContext) {
    let mut calls = 0;
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/dm/42/preferences" => {
            calls += 1;
            if calls == 1 {
                ("200 OK", json!({"enabled":true,"mutual":true,"theme":"sunset","read_through":"99"}))
            } else {
                ("429 Too Many Requests", json!({}))
            }
        }
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    assert!(cx.debug_bounds("dm-wallpaper-sunset").is_some());
    click(cx, "conversation-settings");
    assert!(cx.debug_bounds("theme-sunset").is_some());
    assert!(count(&server, "/api/v1/dm/42/preferences") >= 2);
    for active in [false, true] {
        view.update(cx, |view, cx| {
            view.sync_conversation(active, cx);
            assert!(view.conversation_wallpaper().is_some());
            assert!(view.conversation_settings_trigger(cx).is_some());
            assert!(view.conversation_receipts_enabled("42"));
        });
        cx.run_until_parked();
    }
    draw(cx);
    assert!(cx.debug_bounds("dm-wallpaper-sunset").is_some());
    assert!(cx.debug_bounds("theme-sunset").is_some());
}

#[gpui::test]
fn pair_wallpaper_retries_invalid_preferences_and_never_crosses_channels(cx: &mut TestAppContext) {
    let mut calls = 0;
    let server = MockServer::with_request(move |path, body| match path {
        "/api/v1/dm/42/preferences" => {
            calls += 1;
            // A new or corrupt server theme cannot grant read status or paint stale art.
            let theme = if calls < 3 { "unknown" } else { body["theme"].as_str().unwrap_or("ocean") };
            ("200 OK", json!({"enabled":true,"mutual":true,"theme":theme,"read_through":"99"}))
        }
        "/api/v1/dm/43/preferences" => (
            "200 OK", json!({"enabled":false,"mutual":false,"theme":"default"})
        ),
        "/api/v1/dm/43/messages?limit=30" => history(vec![]),
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    click(cx, "conversation-settings");
    assert!(cx.debug_bounds("theme-ocean").is_none());
    click(cx, "pair-retry");
    assert!(cx.debug_bounds("dm-wallpaper-ocean").is_some());
    click(cx, "theme-forest");
    assert!(cx.debug_bounds("dm-wallpaper-forest").is_some());
    assert!(cx.debug_bounds("dm-wallpaper-ocean").is_none());
    view.update(cx, |view, cx| {
        assert!(view.close_conversation_dialog(cx));
        view.data_mut().unwrap().dms.push(crate::app_api::DMChannel {
            id: "45".into(), channel_id: "43".into(),
            participant: Some(crate::app_api::DMParticipant {user_id:8,username:"other".into(),..Default::default()}),
            ..Default::default()
        });
        view.open_dm_by_user(1, cx);
    });
    draw(cx);
    draw(cx);
    assert!(server.saw("/api/v1/dm/43/preferences"));
    assert!(cx.debug_bounds("dm-wallpaper-forest").is_none());
    assert!(cx.debug_bounds("conversation-settings").is_some());
    view.update(cx, |view, cx| {
        view.data_mut().unwrap().dms[1].participant.as_mut().unwrap().application_id = Some("17".into());
        cx.notify();
    });
    draw(cx);
    assert!(cx.debug_bounds("conversation-settings").is_none());
}

#[gpui::test]
fn pair_receipts_align_compact_clocks_and_stay_beside_one_time_photos(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/dm/42/messages?limit=30" => {
            let mut photo = marker("303", 1, "📷 ①");
            photo["flags"] = json!(1 << 24);
            let mut opened = marker("304", 9, "📷 ①");
            opened["flags"] = json!(1 << 24);
            opened["view_once_opened"] = json!(true);
            // REST history carries author.id, while live events may carry only author_id.
            let mut sent = marker("301", 1, "Hello");
            sent.as_object_mut().unwrap().remove("author_id");
            history(vec![sent, marker("302", 9, "Hi"), photo, opened])
        }
        "/api/v1/dm/42/preferences" => (
            "200 OK",
            json!({"enabled":true,"mutual":true,"theme":"default","read_through":"301"}),
        ),
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, _| {
        view.data_mut().unwrap().me.settings = json!({"appearance":{"messageDensity":"compact"}});
    });
    open_dm(&view, cx, false);

    let sent = cx.debug_bounds("message-clock-301").unwrap();
    let incoming = cx.debug_bounds("message-clock-302").unwrap();
    let read = cx.debug_bounds("receipt-conversation.read-301").unwrap();
    assert_eq!(sent.left(), incoming.left());
    assert_eq!(sent.center().y, read.center().y);
    assert!(read.left() >= sent.right());
    assert!(cx.debug_bounds("receipt-conversation.delivered-302").is_none());

    let photo = cx.debug_bounds("one-time-303").unwrap();
    let delivered = cx.debug_bounds("receipt-conversation.delivered-303").unwrap();
    // compact: the checks stay in the time column, the card starts in the text column
    assert!(delivered.right() <= photo.left());
    assert_eq!(cx.debug_bounds("message-clock-303").unwrap().left(), sent.left());

    click(cx, "one-time-304");
    assert!(cx.debug_bounds("private-open").is_none());
    assert!(!server.saw("/api/v1/dm/42/photos/304/open"));

    // cozy: an ordinary row, with the author line above the card and the card under the name
    view.update(cx, |view, cx| {
        view.data_mut().unwrap().me.settings = json!({});
        cx.notify();
    });
    draw(cx);
    let photo = cx.debug_bounds("one-time-303").unwrap();
    let clock = cx.debug_bounds("message-clock-303").unwrap();
    let checks = cx.debug_bounds("receipt-conversation.delivered-303").unwrap();
    assert_eq!(photo.left(), cx.debug_bounds("message-body-302").unwrap().left());
    assert!(clock.left() > photo.left() && clock.bottom() <= photo.top());
    assert!(checks.left() >= clock.right() && checks.center().y == clock.center().y);
    // deleting moved to the row's toolbar; what would copy or quote the photo is not offered
    cx.simulate_window_hover(true);
    cx.simulate_mouse_move(photo.center(), None, Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("message-action-edit-303").is_none());
    assert!(cx.debug_bounds("message-action-reply-303").is_none());
    click(cx, "message-action-delete-303");
    view.read_with(cx, |view, _| {
        assert_eq!(view.message_ui.delete_confirmation.as_ref().map(|m| m.id.as_str()), Some("303"));
    });
}

#[gpui::test]
fn private_preview_waits_for_focus_without_claiming_a_relationship_block(cx: &mut TestAppContext) {
    let mut checks = 0;
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/dm/42/preferences" => {
            checks += 1;
            let theme = if checks == 2 { "unknown" } else { "default" };
            ("200 OK", json!({"enabled":false,"mutual":false,"theme":theme}))
        }
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    view.update(cx, |v, cx| {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/desktop-app-logo.png");
        v.add_composer_paths("42".into(), vec![file], cx);
    });
    draw(cx);
    click(cx, "attachment-view-once");
    cx.deactivate_window();
    draw(cx);
    assert!(cx.debug_bounds("private-photo-waiting").is_some());
    assert!(cx.debug_bounds("private-photo-error").is_none());
    view.update(cx, |v, cx| {
        assert!(v.private_preview_selected("42"));
        v.send(cx);
    });
    cx.update(|window, _| window.activate_window());
    draw(cx);
    draw(cx);
    assert!(cx.debug_bounds("private-photo-send").is_none());
    click(cx, "private-photo-retry");
    assert_eq!(count(&server, "/api/v1/dm/42/preferences"), 3);
    assert!(cx.debug_bounds("private-photo-hint").is_some());
    assert!(cx.debug_bounds("private-photo-send").is_some());
    assert!(!server.saw("/api/v1/dm/42/photos") && !server.saw("/api/v1/dm/42/messages"));
}

#[gpui::test]
fn private_preview_keeps_the_caption_and_never_falls_back_to_an_ordinary_upload(cx: &mut TestAppContext) {
    let mut attempts = 0;
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/dm/42/preferences" => ("200 OK", json!({"enabled":false,"mutual":false,"theme":"default"})),
        "/api/v1/dm/42/photos" => {
            attempts += 1;
            if attempts == 1 {
                return ("413 Payload Too Large", json!({}));
            }
            let mut row = marker("443", 1, "📷 ①");
            row["flags"] = json!(1 << 24);
            ("200 OK", row)
        }
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    view.update(cx, |view, cx| {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/desktop-app-logo.png");
        view.composer.update(cx, |input, cx| input.set_text("draft caption", cx));
        view.add_composer_paths("42".into(), vec![file], cx);
    });
    draw(cx);
    click(cx, "attachment-view-once");
    assert!(cx.debug_bounds("private-photo-hint").is_some());
    click(cx, "attachment-view-once");
    view.update(cx, |view, cx| assert_eq!(view.composer.read(cx).text(), "draft caption"));
    click(cx, "attachment-view-once");
    view.update(cx, |view, cx| {
        assert!(view.private_preview_selected("42"));
        view.send(cx);
        view.data_mut().unwrap().dms[0].participant.as_mut().unwrap().is_blocked_by_me = Some(true);
        cx.notify();
    });
    draw(cx);
    view.update(cx, |view, cx| {
        assert!(view.private_preview_selected("42"));
        view.send(cx);
        view.data_mut().unwrap().dms[0].participant.as_mut().unwrap().is_blocked_by_me = None;
        cx.notify();
    });
    draw(cx);
    draw(cx);
    assert!(!server.saw("/api/v1/dm/42/photos") && !server.saw("/api/v1/dm/42/messages"));
    click(cx, "private-photo-send");
    assert!(cx.debug_bounds("private-photo-error").is_some());
    view.update(cx, |view, cx| {
        assert!(view.private_preview_selected("42"));
        assert_eq!(view.composer.read(cx).text(), "draft caption");
    });
    click(cx, "private-photo-send");
    assert_eq!(count(&server, "/api/v1/dm/42/photos"), 2);
    assert!(!server.saw("/api/v1/dm/42/messages"));
    view.update(cx, |view, cx| {
        assert!(!view.private_preview_selected("42"));
        assert!(!view.composer_attachments.contains_key("42"));
        assert_eq!(view.composer.read(cx).text(), "draft caption");
    });
}

#[gpui::test]
fn private_photo_requires_new_confirmation_after_a_definitive_refusal(cx: &mut TestAppContext) {
    let mut attempts = 0;
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/dm/42/messages?limit=30" => {
            let mut photo = marker("105", 9, "📷 ①");
            photo["flags"] = json!(1 << 24);
            history(vec![photo])
        }
        "/api/v1/dm/42/preferences" => ("200 OK", json!({"enabled":false,"mutual":false,"theme":"default"})),
        "/api/v1/dm/42/photos/105/open" => {
            attempts += 1;
            if attempts == 1 {
                ("503 Service Unavailable", json!({}))
            } else {
                ("410 Gone", json!({}))
            }
        }
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    click(cx, "one-time-105");
    // A press on the dark area leaves without opening the photo.
    cx.simulate_click(gpui::point(px(30.), px(300.)), Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("private-open").is_none());
    assert_eq!(count(&server, "/api/v1/dm/42/photos/105/open"), 0);
    click(cx, "one-time-105");
    click(cx, "private-open");
    assert!(cx.debug_bounds("private-open").is_none());
    assert_eq!(count(&server, "/api/v1/dm/42/photos/105/open"), 1);
    click(cx, "one-time-105");
    assert_eq!(count(&server, "/api/v1/dm/42/photos/105/open"), 1);
    click(cx, "private-open");
    click(cx, "one-time-105");
    assert!(cx.debug_bounds("private-open").is_none());
    assert_eq!(count(&server, "/api/v1/dm/42/photos/105/open"), 2);
}

#[gpui::test]
fn group_dm_completes_members_and_here_in_the_composer(cx: &mut TestAppContext) {
    let server = MockServer::with_request(|path, body| {
        if path == "/api/v1/messages/dm/42" {
            let mut sent = marker("980", 1, body["content"].as_str().unwrap_or_default());
            sent["mentions"] = body["mentions"].clone();
            return ("200 OK", sent);
        }
        response(path)
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    cx.update(|window, cx| view.update(cx, |view, cx| {
        assert_eq!(view.dm_side_panel_width(), crate::server::CHANNEL_SIDE_PANEL_WIDTH);
        let group = view.dm.as_mut().unwrap().group_members.as_mut().unwrap();
        group.users = vec![
            crate::app_api::DMParticipant { user_id: 1, username: "bench".into(), ..Default::default() },
            crate::app_api::DMParticipant { user_id: 8, username: "mira".into(), display_name: "Deniz".into(), ..Default::default() },
            crate::app_api::DMParticipant { user_id: 11, username: "artist".into(), display_name: "İpek".into(), ..Default::default() },
        ];
        view.composer.read(cx).focus(window);
        for query in ["@all", "@everyone"] {
            view.composer.update(cx, |input, cx| input.set_text(query, cx));
            assert!(!view.composer_autocomplete_key(&gpui::Keystroke::parse("tab").unwrap(), window, cx));
            assert_eq!(view.composer.read(cx).text(), query);
        }
        for (query, expected) in [("@", "<@8> "), ("@mir", "<@8> "), ("@den", "<@8> "), ("@ipe", "<@11> "), ("@her", "@here ")] {
            view.composer.update(cx, |input, cx| input.set_text(query, cx));
            assert!(view.composer_autocomplete_key(&gpui::Keystroke::parse("tab").unwrap(), window, cx));
            assert_eq!(view.composer.read(cx).text(), expected);
        }
        assert!(view.message_ui.composer_mention_here);
    }));
    view.update(cx, |v, cx| v.send(cx));
    draw(cx);
    assert!(server.saw("/api/v1/messages/dm/42"));
    let chip = cx.debug_bounds("message-here-980-0").expect("selected @here in the delivered message");
    assert!(chip.size.width > px(14.) && chip.size.width < px(100.));
    view.update(cx, |v, cx| {
        let mut mixed = marker("981", 9, "@here! mail@here.com @hereafter");
        mixed["mentions"] = json!({"mention_here":true});
        v.apply(vec![
            crate::gateway::parse_event("message_created", mixed),
            crate::gateway::parse_event("message_created", marker("982", 9, "@here")),
        ], cx);
    });
    draw(cx);
    assert!(cx.debug_bounds("message-here-981-0").is_some());
    assert!(cx.debug_bounds("message-here-981-11").is_none());
    assert!(cx.debug_bounds("message-here-981-21").is_none());
    assert!(cx.debug_bounds("message-text-982-0").is_some());
    assert!(cx.debug_bounds("message-here-982-0").is_none());
}

#[gpui::test]
fn group_leave_block_is_opt_in_and_a_failure_keeps_the_conversation(cx: &mut TestAppContext) {
    const PLAIN: &str = "/api/v1/dm/42/group/leave";
    const BLOCK: &str = "/api/v1/dm/42/group/leave?block_readd=true";
    let mut attempts = 0;
    let server = MockServer::with_response(move |path| match path {
        BLOCK => {
            attempts += 1;
            if attempts == 1 { ("403 Forbidden", json!({})) } else { ("200 OK", json!({"left":true})) }
        }
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    view.update(cx, |v, cx| v.dm_card_picked("42".into(), "leave", cx));
    draw(cx);
    assert!(cx.debug_bounds("dm-block-readd").is_none());
    view.update(cx, |v, cx| {
        v.data_mut().unwrap().dms[0].owner_id = Some(9);
        v.dm_card_picked("42".into(), "leave", cx);
    });
    draw(cx);
    click(cx, "dm-block-readd");
    click(cx, "dm-leave-confirm-confirm");
    assert_eq!(count(&server, BLOCK), 1);
    view.update(cx, |v, _| assert!(v.data().unwrap().dms.iter().any(|dm| dm.channel_id == "42")));
    click(cx, "dm-leave-confirm-confirm");
    assert_eq!(count(&server, BLOCK), 2);
    assert!(!server.saw(PLAIN));
    view.update(cx, |v, _| assert!(!v.data().unwrap().dms.iter().any(|dm| dm.channel_id == "42")));
}

#[gpui::test]
fn group_editor_omits_bot_installs_and_rechecks_ownership(cx: &mut TestAppContext) {
    let mut reads = 0;
    let server = MockServer::with_response(move |path| {
        if path != "/api/v1/dm/42/group/access" {
            return response(path);
        }
        reads += 1;
        if reads > 1 {
            return ("403 Forbidden", json!({}));
        }
        (
            "200 OK",
            json!({"owner_id":1,
            "bots":[{"id":15,"application_id":"150","name":"A"},{"id":16,"application_id":"160","name":"B"}]}),
        )
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, true);
    view.update(cx, |view, cx| {
        view.open_edit_group(cx);
    });
    // Paint once without pumping the pending response, like a slow access request.
    cx.update(|window, cx| window.draw(cx).clear());
    let checking = cx.debug_bounds("dialog-card").expect("editor during the permission check");
    view.update(cx, |view, cx| {
        assert!(!view.can_manage_group_editor());
        view.edit_group_toggle(18, cx);
        view.edit_group_save(cx);
        assert!(view.edit_group.is_some());
    });
    draw(cx);
    assert_eq!(cx.debug_bounds("dialog-card"), Some(checking), "the editor moved when access arrived");
    assert_eq!(count(&server, "/api/v1/dm/42/group/access"), 1);
    assert!(cx.debug_bounds("group-bots").is_none());
    view.update(cx, |view, cx| {
        assert!(view.can_manage_group_editor());
        assert!(view.known_group_bot(15));
        view.invalidate_group_rights("42", cx);
    });
    draw(cx);
    assert_eq!(count(&server, "/api/v1/dm/42/group/access"), 2);
    view.update(cx, |view, _| assert!(!view.can_manage_group_editor()));
    assert_eq!(cx.debug_bounds("dialog-card"), Some(checking), "retry must keep the editor in place");
}

#[gpui::test]
fn pair_receipt_burst_refetches_the_latest_watermark_once(cx: &mut TestAppContext) {
    let mut calls = 0;
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/dm/42/messages?limit=30" => history(vec![marker("501", 1, "Son mesaj")]),
        "/api/v1/dm/42/preferences" => {
            calls += 1;
            let read = if calls < 3 { "500" } else { "501" };
            ("200 OK", json!({"enabled":true,"mutual":true,"theme":"default","read_through":read}))
        }
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    assert_eq!(count(&server, "/api/v1/dm/42/preferences"), 1);
    assert!(cx.debug_bounds("receipt-conversation.delivered-501").is_some());
    view.update(cx, |v, cx| {
        // These arrive in one frame while the first request is still pending.
        for _ in 0..5 {
            v.refresh_pair_receipts("42", cx);
        }
    });
    draw(cx);
    draw(cx);
    assert_eq!(count(&server, "/api/v1/dm/42/preferences"), 3);
    assert!(cx.debug_bounds("receipt-conversation.read-501").is_some());
    assert!(cx.debug_bounds("receipt-conversation.delivered-501").is_none());
}

#[gpui::test]
fn private_opened_marker_survives_an_empty_local_state_and_a_history_reload(cx: &mut TestAppContext) {
    let mut consumed = false;
    let server = MockServer::with_response(move |path| match path {
        "/api/v1/dm/42/messages?limit=30" => {
            let mut photo = marker("601", 9, "📷 ①");
            photo["flags"] = json!(1 << 24);
            photo["view_once_opened"] = json!(consumed);
            history(vec![photo])
        }
        "/api/v1/dm/42/preferences" => ("200 OK", json!({"enabled":false,"mutual":false,"theme":"default"})),
        "/api/v1/dm/42/photos/601/open" => {
            consumed = true;
            ("410 Gone", json!({}))
        }
        _ => response(path),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    click(cx, "one-time-601");
    click(cx, "private-open");
    assert!(cx.debug_bounds("one-time-opened-601").is_some());
    view.update(cx, |v, cx| {
        // Throw away the in-memory fence. Only a newly fetched history page
        // can now tell the renderer this photo was consumed on another client.
        v.message_ui.conversation = Default::default();
        v.open_dm_history(0, true, cx);
    });
    draw(cx);
    draw(cx);
    assert_eq!(count(&server, "/api/v1/dm/42/messages?limit=30"), 2);
    assert!(cx.debug_bounds("one-time-opened-601").is_some());
    click(cx, "one-time-601");
    assert!(cx.debug_bounds("private-open").is_none());
    assert_eq!(count(&server, "/api/v1/dm/42/photos/601/open"), 1);
}

#[gpui::test]
fn private_photo_jpeg_is_visible_only_until_focus_loss(cx: &mut TestAppContext) {
    let mut jpeg = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(96, 54, image::Rgb([61, 83, 165]))
        .write_to(&mut jpeg, image::ImageFormat::Jpeg)
        .unwrap();
    let server = MockServer::with_bytes(move |path, _| {
        let (status, body) = match path {
            "/api/v1/dm/42/messages?limit=30" => {
                let mut photo = marker("602", 9, "📷 ①");
                photo["flags"] = json!(1 << 24);
                history(vec![photo])
            }
            "/api/v1/dm/42/preferences" => ("200 OK", json!({"enabled":false,"mutual":false,"theme":"ocean"})),
            "/api/v1/dm/42/photos/602/open" => return ("200 OK", "image/jpeg", jpeg.get_ref().clone()),
            _ => response(path),
        };
        (status, "application/json", body.to_string().into_bytes())
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    open_dm(&view, cx, false);
    click(cx, "one-time-602");
    assert!(cx.debug_bounds("private-photo-content").is_none());
    assert!(!server.saw("/api/v1/dm/42/photos/602/open"));
    click(cx, "private-open");
    let image = cx.debug_bounds("private-photo-content").expect("decoded JPEG");
    // A small photo is shown three times its size, in the middle of the whole window.
    assert_eq!(image.size, gpui::size(px(288.), px(162.)));
    let window = cx.update(|window, _| window.viewport_size());
    assert!((image.center().x - window.width / 2.).abs() < px(1.));
    // A press on the photo keeps it. (Beside it, and Escape, close it.)
    cx.simulate_click(image.center(), Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("private-photo-content").is_some());
    assert!(cx.debug_bounds("private-open").is_none());
    cx.deactivate_window();
    draw(cx);
    assert!(cx.debug_bounds("private-photo-content").is_none());
    cx.update(|window, _| window.activate_window());
    draw(cx);
    draw(cx);
    assert!(cx.debug_bounds("private-photo-content").is_none());
    assert!(cx.debug_bounds("one-time-opened-602").is_some());
    click(cx, "one-time-602");
    assert!(cx.debug_bounds("private-open").is_none());
    assert_eq!(count(&server, "/api/v1/dm/42/photos/602/open"), 1);
}
