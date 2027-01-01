//! Message thread navigation on the same GPUI list and channel composer as forum threads.
use super::*;

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    assert!(bounds.size.height > px(0.) && bounds.size.width > px(0.));
    cx.simulate_click(bounds.center(), Modifiers::none());
    draw(cx);
}

#[gpui::test]
fn message_thread_link_opens_real_channel_locks_and_jumps_back(cx: &mut TestAppContext) {
    let mut state = String::from("open");
    let mut joined = false;
    let mut title = String::from("Outline");
    let server = MockServer::with_request(move |path, body| {
        let url = path.split('?').next().unwrap();
        if url == "/api/v1/channels/qa-guild/qa-lobby/threads" {
            assert!(path.contains("message_ids=900"));
            return (
                "200 OK",
                json!({"success":true,"data":[{"id":"501","name":"Outline","guild_id":"qa-guild",
                "parent_id":"qa-lobby","source_message_id":"900","reply_count":1,"status":"open"}]}),
            );
        }
        let membership = url == "/api/v1/channels/qa-guild/qa-lobby/threads/900/membership";
        if membership || url == "/api/v1/channels/qa-guild/qa-lobby/threads/900" {
            if membership {
                joined = !joined;
                if !joined {
                    return ("200 OK", json!({"success":true}));
                }
            }
            if let Some(status) = body["status"].as_str() {
                state = status.into();
            }
            if let Some(name) = body["name"].as_str() {
                title = name.into();
            }
            let mut post = response("/api/v1/channels/qa-guild/qa-forum/forum/posts/qa-post").1["data"].clone();
            post["id"] = json!("700");
            post["thread_channel_id"] = json!("501");
            post["channel_id"] = json!("qa-lobby");
            post["title"] = json!(title);
            post["is_locked"] = json!(state == "locked");
            post["is_subscribed"] = json!(joined);
            post["status"] = json!(if state == "closed" { "closed" } else { "open" });
            return (
                "200 OK",
                json!({"success":true,"data":{"type":"thread","id":"501","guild_id":"qa-guild",
                "parent_id":"qa-lobby","source_message_id":"900","name":title,"excerpt":"Target message",
                "reply_count":1,"can_create":false,"can_reply":state=="open","can_manage":true,
                "can_join":state!="closed","is_joined":joined,"status":state,"post":post}}),
            );
        }
        if url == "/api/v1/guilds/qa-guild/channels/501/messages" {
            return (
                "200 OK",
                json!({"messages":[{"id":"910","channel_id":"501","guild_id":"qa-guild","type":"default",
                "author":{"id":9,"username":"friend"},"content":"Normal reply","created_at":"2026-11-29T12:01:00Z"}],"page_info":{}}),
            );
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    cx.update(|window, _| window.activate_window());
    view.update(cx, |view, cx| {
        let source = crate::app_api::Message {
            id: "900".into(),
            channel_id: "qa-lobby".into(),
            guild_id: "qa-guild".into(),
            author_id: "9".into(),
            content: "Target message".into(),
            message_type: "default".into(),
            created_at: "2026-11-29T12:00:00Z".into(),
            ..Default::default()
        };
        view.server.as_mut().unwrap().messages = Fetch::Ready(vec![source.clone()].into());
        assert!(view.can_discuss(&source));
        cx.notify();
    });
    draw(cx);
    click(cx, "thread-link-900");
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), Some((Some("qa-guild".into()), "501".into())));
        assert!(view.open_rows().unwrap().iter().any(|row| row.id == "910"));
        assert!(!view.message_thread_reply_denied("501"));
        assert!(!view.message_thread_modal_open());
    });
    let source = cx.debug_bounds("thread-source").expect("source shortcut");
    let actions = cx.debug_bounds("thread-actions").expect("management menu");
    let membership = cx.debug_bounds("thread-membership").expect("membership");
    assert!(actions.left() >= membership.right() && actions.bottom() <= source.top());
    assert!(cx.debug_bounds("thread-label-conversation.join").is_some());
    cx.simulate_mouse_move(membership.center(), None, Modifiers::none());
    click(cx, "thread-membership");
    assert!(server.saw("/api/v1/channels/qa-guild/qa-lobby/threads/900/membership"));
    assert!(cx.debug_bounds("thread-label-conversation.joined").is_some());
    assert_eq!(cx.debug_bounds("thread-membership"), Some(membership));
    cx.simulate_mouse_move(source.center(), None, Modifiers::none());
    cx.simulate_mouse_move(membership.center(), None, Modifiers::none());
    draw(cx);
    assert!(cx.debug_bounds("thread-label-conversation.leave").is_some());
    click(cx, "thread-membership");
    assert!(cx.debug_bounds("thread-label-conversation.join").is_some());

    // Open the same menu as a real click, then pick its second entry.
    // The active status is omitted, so this locks open threads and reopens locked ones.
    click(cx, "thread-actions");
    cx.simulate_keystrokes("down down enter");
    draw(cx);
    view.update(cx, |view, _| {
        assert!(view.message_thread_reply_denied("501"));
        assert!(!view.message_thread_reply_denied("qa-lobby"));
    });
    click(cx, "thread-actions");
    cx.simulate_keystrokes("down down enter");
    draw(cx);
    view.update(cx, |view, _| assert!(!view.message_thread_reply_denied("501")));
    click(cx, "thread-actions");
    cx.simulate_keystrokes("down enter");
    draw(cx);
    click(cx, "thread-title");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("renamed");
    cx.simulate_keystrokes("enter");
    draw(cx);
    view.update(cx, |view, _| {
        let forum = view.server.as_ref().unwrap().forum.as_ref().unwrap();
        assert_eq!(forum.post.as_ref().unwrap().title, "renamed");
        assert!(!view.message_thread_modal_open());
    });
    // Close, then return through the source shortcut while the thread is read-only.
    click(cx, "thread-actions");
    cx.simulate_keystrokes("up enter");
    draw(cx);
    view.update(cx, |view, _| assert!(view.message_thread_reply_denied("501")));
    assert!(cx.debug_bounds("thread-membership").is_none());
    click(cx, "thread-source");
    settle(&view, cx, Some("qa-guild"), "qa-lobby");
}

#[gpui::test]
fn joined_message_threads_follow_the_parent_and_open_an_unloaded_source(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path == "/api/v1/channels/qa-guild/joined-threads" {
            let row = |guild: &str, parent: &str, child: &str, status: &str| json!({
                "guild_id":guild, "parent_id":parent, "source_message_id":"900", "thread_channel_id":child,
                "post_id":"700", "name":"Outline", "status":status, "has_unread":true,
                "unread_count":3, "mention_count":1, "reply_count":8, "last_read_message_id":"901"
            });
            return ("200 OK", json!({"success":true,"data":[
                row("qa-guild", "qa-chat", "501", "locked"),
                row("qa-guild", "qa-chat", "501", "locked"),
                row("qa-guild", "qa-chat", "502", "closed"),
                row("qa-guild", "qa-chat", "503", "archived"),
                row("qa-other", "qa-chat", "504", "open"),
                row("qa-guild", "qa-forum", "505", "open"),
                row("qa-guild", "qa-hidden", "506", "open")
            ]}));
        }
        if path == "/api/v1/channels/qa-guild/qa-chat/threads/900" {
            let mut post = response("/api/v1/channels/qa-guild/qa-forum/forum/posts/qa-post").1["data"].clone();
            post["id"] = json!("700");
            post["thread_channel_id"] = json!("501");
            post["channel_id"] = json!("qa-chat");
            post["title"] = json!("Outline");
            post["is_locked"] = json!(true);
            return ("200 OK", json!({"success":true,"data":{
                "type":"thread", "id":"501", "guild_id":"qa-guild", "parent_id":"qa-chat", "source_message_id":"900",
                "can_join":true, "is_joined":true, "status":"locked",
                "excerpt":"Target message", "can_create":false, "can_reply":false, "can_manage":false, "post":post
            }}));
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    cx.update(|window, _| window.activate_window());
    draw(cx);
    view.update(cx, |view, _| {
        assert_eq!(view.joined_threads("qa-guild", "qa-chat").len(), 1);
        assert_eq!(view.unread.channel("501").unread, 3);
        assert_eq!(view.unread.channel("501").mentions, 1);
        assert_eq!(view.forum_unread.get("501").unwrap().last_read.as_deref(), Some("901"));
        assert!(view.open_rows().is_none_or(|rows| rows.iter().all(|row| row.id != "900")));
    });
    for selector in ["sidebar-thread-502", "sidebar-thread-503", "sidebar-thread-504", "sidebar-thread-505", "sidebar-thread-506"] {
        assert!(cx.debug_bounds(selector).is_none());
    }
    click(cx, "sidebar-thread-501");
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), Some((Some("qa-guild".into()), "501".into())));
        assert!(view.message_thread_reply_denied("501"));
        assert_eq!(view.server.as_ref().unwrap().forum.as_ref().unwrap().channel, "qa-chat");
    });
    assert!(cx.debug_bounds("thread-actions").is_none());
    view.update(cx, |view, cx| {
        view.thread_action_picked("501", "edit", cx);
        assert!(!view.message_thread_modal_open());
    });
    click(cx, "thread-source");
    settle(&view, cx, Some("qa-guild"), "qa-chat");
    view.update(cx, |view, cx| {
        assert!(view.message_thread_event("forum.post.updated", &json!({
            "guild_id":"qa-guild", "channel_id":"qa-chat", "source_message_id":"900",
            "thread_channel_id":"501", "status":"closed"
        }), cx));
        assert!(view.joined_threads("qa-guild", "qa-chat").is_empty());
        cx.notify();
    });
    draw(cx);
    assert!(cx.debug_bounds("sidebar-thread-501").is_none());
}

#[gpui::test]
fn message_thread_creation_submits_the_title_and_exact_source_after_authorization(cx: &mut TestAppContext) {
    let server = MockServer::with_request(move |path, body| {
        let base = "/api/v1/channels/qa-guild/qa-lobby/threads";
        if path.starts_with(&format!("{base}?")) {
            return ("200 OK", json!({"success":true,"data":[]}));
        }
        if let Some(source @ ("900" | "901")) = path.strip_prefix(&format!("{base}/")) {
            return ("200 OK", json!({"success":true,"data":{
                "type":"thread","guild_id":"qa-guild","parent_id":"qa-lobby","source_message_id":source,
                "excerpt":"Source text","can_create":source=="900","can_manage":false,
                "can_reply":false,"can_join":false,"is_joined":false
            }}));
        }
        if path == base {
            assert_eq!(body, json!({"message_id":"900","name":"design"}));
            let mut post = response("/api/v1/channels/qa-guild/qa-forum/forum/posts/qa-post").1["data"].clone();
            post["id"] = json!("700");
            post["thread_channel_id"] = json!("501");
            post["channel_id"] = json!("qa-lobby");
            post["title"] = json!("design");
            post["reply_count"] = json!(0);
            return ("201 Created", json!({"success":true,"data":{
                "type":"thread","id":"501","guild_id":"qa-guild","parent_id":"qa-lobby",
                "source_message_id":"900","excerpt":"Source text","can_create":false,
                "can_reply":true,"can_manage":true,"can_join":true,"is_joined":true,"post":post
            }}));
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    cx.update(|window, _| window.activate_window());
    for id in ["901", "900"] {
        view.update(cx, |view, cx| {
            let row = crate::app_api::Message {
                id: id.to_owned(),
                guild_id: "qa-guild".into(),
                channel_id: "qa-lobby".into(),
                author_id: "9".into(),
                content: "Source text".into(),
                message_type: "default".into(),
                created_at: "2026-11-29T12:00:00Z".into(),
                ..Default::default()
            };
            view.server.as_mut().unwrap().messages = Fetch::Ready(vec![row.clone()].into());
            view.open_discussion(&row, cx);
        });
        draw(cx);
        if id == "901" {
            assert!(cx.debug_bounds("thread-title").is_none());
            view.update(cx, |view, cx| {
                assert!(view.message_thread_modal_open());
                assert!(view.close_discussion(cx));
            });
            draw(cx);
            continue;
        }
        click(cx, "thread-title");
        cx.simulate_keystrokes("enter");
        draw(cx);
        view.update(cx, |view, _| assert!(view.message_thread_modal_open()));
        cx.simulate_input("design");
        cx.simulate_keystrokes("enter");
        draw(cx);
        view.update(cx, |view, _| {
            assert!(!view.message_thread_modal_open());
            assert_eq!(view.open_scope(), Some((Some("qa-guild".into()), "501".into())));
            let post = view.server.as_ref().unwrap().forum.as_ref().unwrap().post.as_ref().unwrap();
            assert_eq!(post.title, "design");
            assert_eq!(post.reply_count, 0);
        });
    }
}

#[gpui::test]
fn source_deletion_cancels_only_its_pending_thread(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path.starts_with("/api/v1/channels/qa-guild/qa-lobby/threads") {
            return ("404 Not Found", json!({}));
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    let deleted =
        |id: &str| crate::gateway::parse_event("message_deleted", json!({"channel_id":"qa-lobby", "message_id":id}));
    view.update(cx, |view, cx| {
        let source = crate::app_api::Message {
            id: "900".into(),
            channel_id: "qa-lobby".into(),
            guild_id: "qa-guild".into(),
            author_id: "9".into(),
            content: "Source".into(),
            message_type: "default".into(),
            ..Default::default()
        };
        view.server.as_mut().unwrap().messages = Fetch::Ready(vec![source.clone()].into());
        view.open_discussion(&source, cx);
        view.apply(vec![deleted("899")], cx);
        assert!(view.message_thread_modal_open());
        view.apply(vec![deleted("900")], cx);
        assert!(!view.message_thread_modal_open());
    });
    draw(cx);
    view.update(cx, |home, _| assert!(!home.message_thread_modal_open()));
}

/// The web opens a thread beside its channel. The channel must not reload, neither then nor when the thread closes.
#[gpui::test]
fn a_thread_opens_beside_its_channel_without_reloading_it(cx: &mut TestAppContext) {
    use std::sync::{Arc, Mutex};
    let seen: Arc<Mutex<Vec<String>>> = Default::default();
    let log = seen.clone();
    let sent: Arc<Mutex<Vec<String>>> = Default::default();
    let posts = sent.clone();
    let server = MockServer::with_request(move |path, body| {
        log.lock().unwrap().push(path.to_owned());
        if body["content"].is_string() {
            posts.lock().unwrap().push(path.to_owned());
        }
        if path == "/api/v1/channels/qa-guild/qa-lobby/threads/900" {
            let mut post = response("/api/v1/channels/qa-guild/qa-forum/forum/posts/qa-post").1["data"].clone();
            post["id"] = json!("700");
            post["thread_channel_id"] = json!("501");
            post["channel_id"] = json!("qa-lobby");
            return ("200 OK", json!({"success":true,"data":{"type":"thread","id":"501","guild_id":"qa-guild",
                "parent_id":"qa-lobby","source_message_id":"900","excerpt":"Source","can_create":false,
                "can_reply":true,"can_manage":false,"can_join":true,"is_joined":true,"status":"open","post":post}}));
        }
        if path.starts_with("/api/v1/channels/qa-guild/qa-lobby/threads?") {
            return ("200 OK", json!({"success":true,"data":[]}));
        }
        if path.split('?').next() == Some("/api/v1/guilds/qa-guild/channels/501/messages") {
            return ("200 OK", json!({"messages":[{"id":"910","channel_id":"501","guild_id":"qa-guild","type":"default",
                "author":{"id":9,"username":"friend"},"content":"Reply","created_at":"2026-11-29T12:01:00Z"}],"page_info":{}}));
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(gpui::size(px(1500.), px(800.)));
    let row = |id: u64| crate::app_api::Message {
        id: id.to_string(),
        channel_id: "qa-lobby".into(),
        guild_id: "qa-guild".into(),
        author_id: "9".into(),
        content: format!("Line {id}"),
        message_type: "default".into(),
        created_at: format!("2026-11-29T12:{:02}:00Z", id % 60),
        ..Default::default()
    };
    view.update(cx, |view, cx| {
        view.server.as_mut().unwrap().messages = Fetch::Ready((900..930).map(row).collect::<Vec<_>>().into());
        view.composer.update(cx, |input, cx| input.set_text("half written", cx));
        cx.notify();
    });
    draw(cx);
    view.update(cx, |view, cx| {
        view.server.as_ref().unwrap().messages_list.scroll_to(gpui::ListOffset { item_ix: 4, offset_in_item: px(3.) });
        cx.notify();
    });
    draw(cx);
    let place = |view: &HomeView| {
        let top = view.server.as_ref().unwrap().messages_list.logical_scroll_top();
        (top.item_ix, top.offset_in_item)
    };
    let before = view.read_with(cx, |view, _| place(view));
    let route = view.read_with(cx, |view, _| view.active_route());
    let header = cx.debug_bounds("channel-header-title").unwrap();
    seen.lock().unwrap().clear();

    view.update(cx, |view, cx| {
        let source = row(900);
        view.open_discussion(&source, cx);
    });
    draw(cx);
    let first_card = cx.debug_bounds("channel-chat-card").expect("no blank channel on entry");
    let first_panel = cx.debug_bounds("thread-workspace").unwrap();
    // A cold first render can exceed the entire CSS animation duration.
    cx.executor().advance_clock(std::time::Duration::from_millis(250));
    draw(cx);
    let middle = cx.debug_bounds("thread-workspace").unwrap();
    for _ in 0..3 {
        cx.executor().advance_clock(std::time::Duration::from_millis(45));
        draw(cx);
    }
    view.read_with(cx, |view, cx| {
        assert_eq!(view.open_scope().unwrap().1, "501");
        assert!(view.active_route() == route, "a thread is not a page of its own");
        assert_eq!(view.composer.read(cx).text(), "");
    });
    let card = cx.debug_bounds("channel-chat-card").expect("the channel stays on screen");
    let thread = cx.debug_bounds("thread-workspace").expect("the thread is beside it");
    assert_eq!(first_card, card);
    if crate::navigation::animations_enabled() {
        assert!(first_panel.left() > middle.left() && middle.left() > thread.left(),
            "thread entry: {first_panel:?} -> {middle:?} -> {thread:?}");
    }
    assert!(card.right() <= thread.left() + px(1.) && card.size.width >= px(380.));
    assert_eq!(cx.debug_bounds("channel-header-title").unwrap().origin, header.origin);
    let asked = seen.lock().unwrap().clone();
    assert!(asked.iter().any(|path| path.contains("/channels/501/messages")));
    assert!(!asked.iter().any(|path| path.contains("qa-lobby/messages") || path.contains("/members")), "{asked:?}");

    // A press in the channel puts its own composer, draft and place back in use. The thread stays open.
    cx.simulate_click(gpui::point(card.left() + px(200.), card.top() + px(6.)), Modifiers::none());
    draw(cx);
    view.read_with(cx, |view, cx| {
        assert_eq!(view.open_scope().unwrap().1, "qa-lobby");
        assert_eq!(view.composer.read(cx).text(), "half written");
        assert_eq!(place(view), before);
    });
    assert!(cx.debug_bounds("thread-workspace").is_some());
    view.update(cx, |view, cx| view.send(cx));
    draw(cx);
    assert!(sent.lock().unwrap().iter().all(|path| path.contains("qa-lobby")), "{:?}", sent.lock().unwrap());
    assert!(!sent.lock().unwrap().is_empty());

    // Live messages reach both chats, whichever is in use.
    let message = |id: &str, channel: &str| crate::gateway::parse_event("message_created", json!({
        "id":id,"channel_id":channel,"guild_id":"qa-guild","type":"default","content":"Live","author":{"id":9,"username":"friend"},
        "created_at":"2026-11-29T13:00:00Z"
    }));
    view.update(cx, |view, cx| view.apply(vec![message("990", "qa-lobby"), message("991", "501")], cx));
    draw(cx);
    view.update(cx, |view, cx| {
        assert!(view.open_rows().unwrap().iter().any(|row| row.id == "990"));
        assert!(view.activate_pane("501", cx));
        assert!(view.open_rows().unwrap().iter().any(|row| row.id == "991"));
        assert!(view.open_rows().unwrap().iter().all(|row| row.channel_id == "501"));
    });
    draw(cx);
    let input = view.read_with(cx, |view, _| view.composer.clone());
    cx.update(|window, cx| input.read(cx).focus(window));
    cx.simulate_input("reply");
    draw(cx);

    seen.lock().unwrap().clear();
    click(cx, "thread-back");
    if crate::navigation::animations_enabled() {
        cx.executor().advance_clock(std::time::Duration::from_millis(210));
        draw(cx);
        assert!(cx.debug_bounds("thread-workspace").unwrap().left() > thread.left());
        assert_eq!(cx.debug_bounds("channel-chat-card"), Some(card));
        for _ in 0..3 {
            cx.executor().advance_clock(std::time::Duration::from_millis(40));
            draw(cx);
        }
    }
    view.read_with(cx, |view, _| {
        assert_eq!(view.open_scope().unwrap().1, "qa-lobby");
        assert!(view.open_rows().unwrap().iter().any(|row| row.id == "905"));
        assert_eq!(view.drafts.message("501"), "reply");
    });
    assert!(cx.debug_bounds("thread-workspace").is_none());
    let asked = seen.lock().unwrap().clone();
    assert!(!asked.iter().any(|path| path.contains("qa-lobby") || path.contains("/members") || path.contains("/messages")), "{asked:?}");
}

/// A thread its message already names opens on the click, with the message skeleton, before the server answers.
#[gpui::test]
fn a_known_thread_opens_at_once_and_a_new_one_shows_its_dialog(cx: &mut TestAppContext) {
    let gone = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let removed = gone.clone();
    let server = MockServer::with_response(move |path| {
        let url = path.split('?').next().unwrap();
        if url == "/api/v1/channels/qa-guild/qa-lobby/threads" {
            return ("200 OK", json!({"success":true,"data":[{"id":"501","name":"Outline","guild_id":"qa-guild",
                "parent_id":"qa-lobby","source_message_id":"900","reply_count":4,"status":"open"}]}));
        }
        if let Some(source) = url.strip_prefix("/api/v1/channels/qa-guild/qa-lobby/threads/") {
            let mut data = json!({"type":"thread","guild_id":"qa-guild","parent_id":"qa-lobby","source_message_id":source,
                "excerpt":"Source","can_create":true,"can_reply":false,"can_manage":false});
            if source == "900" && !removed.load(std::sync::atomic::Ordering::SeqCst) {
                let mut post = response("/api/v1/channels/qa-guild/qa-forum/forum/posts/qa-post").1["data"].clone();
                post["id"] = json!("700");
                post["thread_channel_id"] = json!("501");
                post["channel_id"] = json!("qa-lobby");
                post["title"] = json!("Fresh title");
                data["id"] = json!("501");
                data["can_reply"] = json!(true);
                data["can_manage"] = json!(true);
                data["post"] = post;
            }
            return ("200 OK", json!({"success":true,"data":data}));
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(gpui::size(px(1500.), px(800.)));
    let row = |id: &str| crate::app_api::Message {
        id: id.into(),
        channel_id: "qa-lobby".into(),
        guild_id: "qa-guild".into(),
        author_id: "9".into(),
        content: "Source".into(),
        message_type: "default".into(),
        created_at: "2026-11-29T12:00:00Z".into(),
        ..Default::default()
    };
    view.update(cx, |view, cx| {
        view.server.as_mut().unwrap().messages = Fetch::Ready(vec![row("900"), row("901")].into());
        cx.notify();
    });
    draw(cx);
    assert!(cx.debug_bounds("thread-link-900").is_some());

    // The frame right after the click: nothing was answered yet.
    view.update(cx, |view, cx| view.open_discussion(&row("900"), cx));
    cx.update(|window, cx| window.draw(cx).clear());
    for selector in ["channel-chat-card", "thread-workspace", "chat-message-skeleton", "thread-source-skeleton"] {
        assert!(cx.debug_bounds(selector).is_some(), "missing {selector}");
    }
    assert!(cx.debug_bounds("thread-actions").is_none());
    view.update(cx, |view, _| assert!(!view.message_thread_reply_denied("501") && !view.message_thread_modal_open()));
    draw(cx);
    assert!(cx.debug_bounds("thread-source-skeleton").is_none() && cx.debug_bounds("thread-actions").is_some());
    view.read_with(cx, |view, _| {
        assert_eq!(view.server.as_ref().unwrap().forum.as_ref().unwrap().post.as_ref().unwrap().title, "Fresh title");
    });
    // The narrow layout must cover the channel without squeezing it. Back
    // brings the channel back beneath the outgoing panel, even before it ends.
    for _ in 0..4 {
        cx.executor().advance_clock(std::time::Duration::from_millis(45));
        draw(cx);
    }
    cx.simulate_resize(gpui::size(px(970.), px(760.)));
    draw(cx);
    assert!(cx.debug_bounds("thread-workspace").is_some());
    assert!(cx.debug_bounds("channel-chat-card").is_none());
    assert!(cx.debug_bounds("thread-resize").is_none());
    click(cx, "thread-back");
    assert!(cx.debug_bounds("channel-chat-card").is_some());
    // A new action during the exit must not be dismissed by the first thread.

    // No thread yet: the dialog is there at once, and Enter does nothing before the server allows it.
    view.update(cx, |view, cx| view.open_discussion(&row("901"), cx));
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("thread-title").is_some() && cx.debug_bounds("thread-source-skeleton").is_some());
    draw(cx);
    assert!(cx.debug_bounds("thread-title").is_some() && cx.debug_bounds("thread-source-skeleton").is_none());
    view.update(cx, |view, cx| assert!(view.close_discussion(cx)));

    // The thread was deleted since the row was drawn: the server's answer wins.
    gone.store(true, std::sync::atomic::Ordering::SeqCst);
    view.update(cx, |view, cx| view.open_discussion(&row("900"), cx));
    draw(cx);
    assert!(cx.debug_bounds("thread-workspace").is_none() && cx.debug_bounds("thread-title").is_some());
    view.read_with(cx, |view, _| assert_eq!(view.open_scope().unwrap().1, "qa-lobby"));
}
