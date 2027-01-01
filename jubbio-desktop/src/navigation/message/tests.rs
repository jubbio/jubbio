mod suggestions;
mod suggestions_chat;
mod message_thread;
mod suggestions_profile;
mod suggestions_developer;
mod suggestions_desktop;
mod suggestions_guilds;
mod nav_parity;
mod role_parity;
mod member_roster;
mod read_shortcut;
mod discover_guest;

use crate::{
    app_api::{Channel, ChannelCategory},
    home::{Fetch, HomeView},
    session_refresh::{Access, Session},
};
use gpui::{px, size, Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::{json, Value};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::Duration,
};

struct LocalSession(String);

impl Session for LocalSession {
    fn base(&self) -> String {
        self.0.clone()
    }
    fn access(&self) -> Result<Access, crate::api::ApiError> {
        Ok(Access {
            token: "test-access".into(),
            revision: 0,
        })
    }
    fn refresh(&self, _: u64) -> Result<Access, crate::api::ApiError> {
        self.access()
    }
    fn sign_out(&self) {}
}

pub(crate) struct MockServer {
    address: std::net::SocketAddr,
    requests: Arc<Mutex<Vec<String>>>,
    stopped: Arc<AtomicBool>,
    task: Option<JoinHandle<()>>,
}

impl MockServer {
    fn new() -> Self {
        Self::with_response(response)
    }

    pub(crate) fn with_response(mut respond: impl FnMut(&str) -> (&'static str, Value) + Send + 'static) -> Self {
        Self::with_request(move |path, _| respond(path))
    }

    pub(crate) fn with_request(mut respond: impl FnMut(&str, Value) -> (&'static str, Value) + Send + 'static) -> Self {
        Self::with_bytes(move |path, bytes| {
            let (status, body) = respond(path, serde_json::from_slice(bytes).unwrap_or_default());
            (status, "application/json", body.to_string().into_bytes())
        })
    }

    pub(crate) fn with_bytes(
        mut respond: impl FnMut(&str, &[u8]) -> (&'static str, &'static str, Vec<u8>) + Send + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stopped = Arc::new(AtomicBool::new(false));
        let task_requests = requests.clone();
        let task_stopped = stopped.clone();
        let task = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if task_stopped.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(mut stream) = stream else { break };
                stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut reader = BufReader::new(&mut stream);
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or_default() == 0 {
                    continue;
                }
                let Some(path) = line.split_whitespace().nth(1).map(str::to_owned) else {
                    continue;
                };
                let mut length = 0;
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap_or_default() == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':') {
                        if name.eq_ignore_ascii_case("content-length") {
                            length = value.trim().parse::<usize>().unwrap_or(0);
                        }
                    }
                }
                let mut bytes = vec![0; length.min(1024 * 1024)];
                if reader.read_exact(&mut bytes).is_err() { continue; }
                task_requests.lock().unwrap().push(path.clone());
                let (status, mime, body) = respond(&path, &bytes);
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(&body);
            }
        });
        Self {
            address,
            requests,
            stopped,
            task: Some(task),
        }
    }

    pub(crate) fn saw(&self, expected: &str) -> bool {
        self.requests.lock().unwrap().iter().any(|request| request == expected)
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(self.address);
        self.task.take().unwrap().join().unwrap();
    }
}

pub(crate) fn response(path: &str) -> (&'static str, Value) {
    // The legacy named fixture rooms map to reserved numeric wire IDs in
    // guild_community::entry under cfg(test). Keep the authorization request.
    if let Some(room) = path.strip_prefix("/api/v1/guilds/9100").and_then(|s| s.strip_suffix("/entry")) {
        if matches!(room, "1/rooms/92001" | "1/rooms/92002" | "1/rooms/92003" | "2/rooms/92001" | "2/rooms/92002") {
            return ("200 OK", json!({"protected":false, "admitted":true}));
        }
    }
    if path == "/api/v1/guilds/qa-guild/leave" {
        return ("200 OK", json!({"message":"Left guild"}));
    }
    if matches!(
        path,
        "/api/v1/guilds/qa-guild/channels" | "/api/v1/guilds/qa-other/channels"
    ) {
        return (
            "200 OK",
            json!([{"channels":[
                {"id":"qa-lobby","name":"Lobby","type":"text","effective_permissions":"18446744073709551615"},
                {"id":"qa-chat","name":"Chat","type":"text","effective_permissions":"18446744073709551615"},
                {"id":"qa-forum","name":"Forum","type":"forum","effective_permissions":"18446744073709551615"}
            ]}]),
        );
    }
    if path == "/api/v1/channels/qa-guild/qa-forum/forum/read-states" {
        return ("200 OK", json!({"data":[],"has_more":true,"next_cursor":"800"}));
    }
    if path == "/api/v1/channels/qa-guild/qa-forum/forum/read-states?before=800" {
        return (
            "200 OK",
            json!({"data":[{"channel_id":"qa-thread","guild_id":"qa-guild","forum_channel_id":"qa-forum","post_id":"qa-post"}],"has_more":false}),
        );
    }
    if path == "/api/v1/channels/qa-guild/qa-forum/forum/posts/qa-post" {
        return (
            "200 OK",
            json!({"success":true,"data":{
                "id":"qa-post", "guild_id":"qa-guild", "channel_id":"qa-forum", "thread_channel_id":"qa-thread",
                "title":"Test topic", "content":"Topic body", "author_id":42, "status":"open",
                "is_pinned":false, "is_locked":false, "is_private":false, "is_answered":false, "is_archived":false,
                "upvote_count":0, "downvote_count":0, "score":0, "reply_count":1, "view_count":0,
                "thumbnail_url":"", "is_subscribed":false, "tags":[], "created_at":"2026-11-29T12:00:00Z",
                "updated_at":"2026-11-29T12:00:00Z", "last_activity_at":"2026-11-29T12:00:00Z"
            }}),
        );
    }
    if let Some((route, query)) = path.split_once('?') {
        if route == "/api/v1/channels/qa-guild/qa-forum/forum/posts" {
            let next = query.split('&').any(|parameter| parameter == "page=2");
            let mut post = response("/api/v1/channels/qa-guild/qa-forum/forum/posts/qa-post").1["data"].clone();
            if next {
                post["id"] = json!("qa-next-post");
                post["thread_channel_id"] = json!("qa-next-thread");
            }
            return ("200 OK", json!({"success":true,"data":{
                "posts":[post], "total":2, "page":if next { 2 } else { 1 },
                "limit":20, "total_pages":2, "has_more":!next
            }}));
        }
        if let Some(channel) = route.strip_suffix("/messages").and_then(|path| path.rsplit('/').next()) {
            let rows: Vec<_> = if query.split('&').any(|parameter| parameter == "around=900") {
                vec![
                    json!({"id":"900","channel_id":channel,"content":"Target message","created_at":"2026-11-29T12:00:00Z"}),
                ]
            } else {
                Vec::new()
            };
            return ("200 OK", json!({"messages":rows, "page_info":{}}));
        }
    }
    ("404 Not Found", json!({"message":"Missing fixture"}))
}

fn categories() -> Vec<ChannelCategory> {
    vec![ChannelCategory {
        channels: [("qa-lobby", "text"), ("qa-chat", "text"), ("qa-forum", "forum")]
            .into_iter()
            .map(|(id, kind)| Channel {
                id: id.into(),
                name: id.into(),
                channel_type: kind.into(),
                effective_permissions: Some(u64::MAX),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }]
}

pub(crate) fn fixture<'a>(cx: &'a mut TestAppContext, server: &MockServer) -> (Entity<HomeView>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    let (view, cx) = cx.add_window_view(|_, cx| {
        let mut view = HomeView::create(cx, false);
        view.bench_start("chat-search".into(), cx);
        view.bench = None;
        view.message_search.search_open = false;
        view.data_mut().unwrap().session = Arc::new(LocalSession(format!("http://{}", server.address)));
        view.realtime.status = crate::gateway::ConnectionStatus::Connected;
        view.server.as_mut().unwrap().set_channels(Fetch::Ready(categories()));
        view
    });
    cx.simulate_resize(size(px(1280.0), px(800.0)));
    (view, cx)
}

fn settle(view: &Entity<HomeView>, cx: &mut VisualTestContext, guild: Option<&str>, channel: &str) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), Some((guild.map(str::to_owned), channel.into())));
        let pagination = if guild.is_none() {
            &view.dm.as_ref().unwrap().pagination
        } else {
            &view.server.as_ref().unwrap().pagination
        };
        assert_eq!(pagination.highlight.as_ref().map(|(id, _)| id.as_str()), Some("900"));
        assert!(view
            .open_rows()
            .unwrap()
            .iter()
            .any(|row| row.id == "900" && row.channel_id == channel));
    });
    assert!(cx.debug_bounds("message-text-900-0").is_some());
}

fn dm_sidebar_fixture<'a>(cx: &'a mut TestAppContext, server: &MockServer) -> (Entity<HomeView>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    let (view, cx) = cx.add_window_view(|_, cx| {
        use crate::app_api::{DMChannel, DMParticipant};
        let mut view = HomeView::create(cx, false);
        view.bench_start("shell".into(), cx);
        view.bench = None;
        view.data_mut().unwrap().session = Arc::new(LocalSession(format!("http://{}", server.address)));
        view.data_mut().unwrap().dms = vec![DMChannel {
            id: "41".into(),
            channel_id: "42".into(),
            participant: Some(DMParticipant { user_id: 9, username: "friend".into(), ..Default::default() }),
            ..Default::default()
        }];
        view
    });
    cx.simulate_resize(size(px(1280.0), px(1200.0)));
    (view, cx)
}

fn grip(cx: &mut VisualTestContext, selector: &'static str) -> gpui::Point<gpui::Pixels> {
    cx.update(|window, cx| window.draw(cx).clear());
    cx.debug_bounds(selector).expect(selector).center()
}

#[gpui::test]
fn sidebar_resize_ends_on_missed_up_outside_release_and_deactivation(cx: &mut TestAppContext) {
    use gpui::{point, MouseButton::{Left, Right}};
    let server = MockServer::new();
    let (_view, cx) = dm_sidebar_fixture(cx, &server);
    cx.update(|window, _| window.activate_window());
    let mods = Modifiers::none();
    let handle = "sidebar-handle";
    // The top banner can shift the handle's vertical center during a drag.
    let start = grip(cx, handle);
    let moved = start + point(px(74.), px(0.));
    cx.simulate_mouse_move(start, None, mods);
    cx.simulate_mouse_down(start, Left, mods);
    cx.simulate_mouse_move(moved, Some(Left), mods);
    assert_eq!(grip(cx, handle).x, moved.x);
    // No up event. Even the very first unpressed move must leave the width alone.
    cx.simulate_mouse_move(start, None, mods);
    assert_eq!(grip(cx, handle).x, moved.x);
    cx.simulate_mouse_move(start, Some(Left), mods);
    assert_eq!(grip(cx, handle).x, moved.x);

    cx.simulate_mouse_down(moved, Left, mods);
    cx.simulate_mouse_up(point(px(-30.), px(-20.)), Left, mods);
    cx.simulate_mouse_move(start, Some(Left), mods);
    assert_eq!(grip(cx, handle).x, moved.x);

    cx.simulate_mouse_down(moved, Left, mods);
    cx.simulate_mouse_move(start, Some(Right), mods);
    assert_eq!(grip(cx, handle).x, moved.x);
    cx.simulate_mouse_down(moved, Left, mods);
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.simulate_mouse_move(start, Some(Left), mods);
    assert_eq!(grip(cx, handle).x, moved.x);

    // A new press on an unrelated target can't pick up a missed release.
    cx.simulate_mouse_down(moved, Left, mods);
    cx.simulate_mouse_down(point(px(750.), px(650.)), Left, mods);
    cx.simulate_mouse_move(start, Some(Left), mods);
    cx.simulate_mouse_up(start, Left, mods);
    assert_eq!(grip(cx, handle).x, moved.x);
    cx.simulate_mouse_down(moved, Left, mods);
    cx.simulate_mouse_move(start, Some(Left), mods);
    cx.simulate_mouse_up(start, Left, mods);
    assert_eq!(grip(cx, handle).x, start.x);
}

#[cfg(debug_assertions)]
#[gpui::test]
fn thread_and_forum_resize_ignore_hover_after_a_lost_release(cx: &mut TestAppContext) {
    use gpui::{point, MouseButton::Left};
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    for (page, handle) in [("chat-history", "thread-resize"), ("forum-list", "forum-panel-handle")] {
        let (_view, window) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start(page.into(), cx);
            home.bench = None;
            if page == "forum-list" {
                let forum = home.server.as_mut().unwrap().forum.as_mut().unwrap();
                let Fetch::Ready(posts) = &forum.posts else { panic!("expected local posts") };
                forum.post = posts.first().cloned();
            } else {
                home.seed_message_thread_preview(true, "locked", cx);
            }
            home
        });
        window.simulate_resize(size(px(1640.), px(920.)));
        window.update(|window, cx| window.draw(cx).clear());
        window.executor().advance_clock(Duration::from_millis(350));
        let start = grip(window, handle);
        let mods = Modifiers::none();
        window.simulate_mouse_move(start, None, mods);
        window.simulate_mouse_down(start, Left, mods);
        window.simulate_mouse_move(start - point(px(55.), px(0.)), Some(Left), mods);
        let moved = grip(window, handle);
        assert!(moved.x < start.x, "{handle}: {start:?} -> {moved:?}");
        window.simulate_mouse_move(start, None, mods);
        window.simulate_mouse_move(start, Some(Left), mods);
        assert_eq!(grip(window, handle), moved, "{handle}");
        window.simulate_mouse_up(start, Left, mods);
    }
}

#[gpui::test]
fn dashboard_widget_dialogs_stay_centered_on_the_window(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/auth/me" => ("200 OK", json!({"id":7,"username":"test","settings":{"home":{"dashboard":{
            "widgets":[{"id":"links"},{"id":"todos"},{"id":"scheduled"}],
            "todos":[{"id":"one","title":"Test"}]
        }}}})),
        "/api/v1/auth/me/companion" => ("200 OK", json!({"success":true,"message":"OK","companion":{}})),
        _ => ("200 OK", json!({"success":true,"items":[]})),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| view.open_home_by_user(cx));
    cx.run_until_parked();
    let scroll = view.update(cx, |view, _| view.home_dash.as_ref().unwrap().scroll.clone());
    for (button, max_width) in [
        ("add-dashboard-link", 448.),
        ("edit-todo-one", 480.),
        ("dashboard-schedule-empty", 480.),
    ] {
        cx.simulate_resize(size(px(1280.), px(1200.)));
        cx.update(|window, cx| window.draw(cx).clear());
        let trigger = cx.debug_bounds(button).expect(button);
        cx.simulate_click(trigger.center(), Modifiers::none());
        for (width, height, offset) in [(1280., 1200., 0.), (440., 560., -200.)] {
            cx.simulate_resize(size(px(width), px(height)));
            scroll.set_offset(gpui::point(px(0.), px(offset)));
            cx.update(|window, cx| window.draw(cx).clear());
            assert_eq!(scroll.offset().y, px(offset));
            let dialog = cx.debug_bounds("dialog-card")
                .unwrap_or_else(|| panic!("{button} at {trigger:?} did not open a dialog at {width}×{height}"));
            assert!((f32::from(dialog.center().x) - width / 2.).abs() <= 1., "{button}: {dialog:?}");
            assert!((f32::from(dialog.center().y) - height / 2.).abs() <= 1., "{button}: {dialog:?}");
            assert_eq!(dialog.size.width, px((width - 32.).min(max_width)));
            if button == "add-dashboard-link" {
                assert!(cx.debug_bounds("save-link").unwrap().right() <= dialog.right());
            }
        }
        if button == "edit-todo-one" {
            // TestWindow skips the next-frame callback that focuses a newly opened dialog.
            cx.update(|window, cx| {
                jubbio_ui::focus::cycle(window, cx, true);
                assert!(jubbio_ui::focus::in_dialog(window, cx));
            });
            cx.simulate_keystrokes("escape");
        } else {
            // A click over the sidebar must hit the backdrop, even outside the board.
            cx.simulate_click(gpui::point(px(8.), px(100.)), Modifiers::none());
        }
        cx.update(|window, cx| window.draw(cx).clear());
        assert!(cx.debug_bounds("dialog-card").is_none(), "{button} dialog stayed open");
    }
}

#[gpui::test]
fn dashboard_library_centers_on_window_and_adds_to_draft(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| view.dashboard_scene_example(None, "compact", cx));
    for button in ["dashboard-customize", "dashboard-add"] {
        cx.update(|window, cx| window.draw(cx).clear());
        let bounds = cx.debug_bounds(button).unwrap();
        cx.simulate_click(bounds.center(), Modifiers::none());
    }
    for (width, height) in [(1536., 816.), (600., 720.), (1280., 900.)] {
        cx.simulate_resize(size(px(width), px(height)));
        cx.update(|window, cx| window.draw(cx).clear());
        let dialog = cx.debug_bounds("dialog-card").unwrap();
        let list = cx.debug_bounds("widget-library-list").unwrap();
        let first = cx.debug_bounds("library-todos").unwrap();
        let second = cx.debug_bounds("library-quickAccess").unwrap();
        assert!((f32::from(dialog.center().x) - width / 2.).abs() <= 1., "{dialog:?}");
        assert!((f32::from(dialog.center().y) - height / 2.).abs() <= 1., "{dialog:?}");
        assert_eq!(dialog.size.width, px((width - 32.).min(672.)));
        assert!((f32::from(list.size.height) - height * 0.65).abs() <= 1.);
        assert!(list.bottom() < dialog.bottom());
        assert_eq!(first.top() == second.top(), width >= 640.);
        assert_eq!(first.left(), list.left() + px(4.));
        assert_eq!(first.top(), list.top() + px(4.));
        let last = cx.debug_bounds("library-quests").unwrap();
        // The test font can wrap the description to two lines. A lone grid item must
        // end after its copy, never expand into an empty scrollable panel.
        let lines = (f32::from(last.size.height) - 172.) / 19.5;
        assert!((lines - 1.).abs() < 0.05 || (lines - 2.).abs() < 0.05, "{last:?}");
        assert_eq!(last.size.width, first.size.width);
    }
    let add = cx.debug_bounds("library-todos").unwrap();
    cx.simulate_click(add.center(), Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("dashboard-widget-todos").is_some());
    view.update(cx, |view, _| {
        assert!(matches!(&view.home_dash.as_ref().unwrap().settings, Fetch::Ready(data) if data.widgets.len() == 2));
    });
}

#[gpui::test]
fn dashboard_drops_into_a_scrolled_empty_slot_and_saves_it(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| match path {
        "/api/v1/auth/me" => ("200 OK", json!({"id":7,"username":"test","settings":{"home":{"dashboard":{
            "widgets":[
                {"id":"note","width":"full"},
                {"id":"todos","width":"wide"},
                {"id":"scheduled","width":"small","anchor":{"columns":12,"row":26,"end":12}}
            ]
        }}}})),
        _ => ("200 OK", json!({"success":true,"items":[]})),
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    cx.simulate_resize(size(px(1440.), px(820.)));
    view.update(cx, |view, cx| view.open_home_by_user(cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
    let customize = cx.debug_bounds("dashboard-customize").unwrap();
    cx.simulate_click(customize.center(), Modifiers::none());
    let scroll = view.update(cx, |view, _| view.home_dash.as_ref().unwrap().scroll.clone());
    scroll.set_offset(gpui::point(px(0.), px(-320.)));
    cx.update(|window, cx| window.draw(cx).clear());
    assert_eq!(scroll.offset().y, px(-320.));
    let todos = cx.debug_bounds("dashboard-widget-todos").unwrap();
    let source = cx.debug_bounds("dashboard-widget-scheduled").unwrap();
    let start = cx.debug_bounds("dashboard-grip-scheduled").unwrap().center();
    let end = start + gpui::point(px(-9.), todos.top() - source.top() + px(5.));
    cx.simulate_mouse_down(start, gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(end, Some(gpui::MouseButton::Left), Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    let preview = cx.debug_bounds("dashboard-drop-slot").expect("empty slot preview");
    assert_eq!(preview.origin, gpui::point(source.left(), todos.top()));
    assert_eq!(preview.size, source.size);
    cx.simulate_mouse_up(end, gpui::MouseButton::Left, Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    let moved = cx.debug_bounds("dashboard-widget-scheduled").unwrap();
    assert_eq!(moved.top(), cx.debug_bounds("dashboard-widget-todos").unwrap().top());
    assert_eq!(moved.left(), source.left());
    assert_eq!(moved.size, source.size);
    let save = cx.debug_bounds("dashboard-save").unwrap();
    cx.simulate_click(save.center(), Modifiers::none());
    cx.run_until_parked();
    view.update(cx, |view, _| {
        let Fetch::Ready(data) = &view.home_dash.as_ref().unwrap().settings else { panic!() };
        let slot = data.widgets.iter().find(|w| w.id == "scheduled").unwrap().anchor.unwrap();
        assert_eq!((slot.columns, slot.row, slot.end), (12, 13, 12));
    });
}

#[gpui::test]
fn dashboard_resize_handles_match_web_and_drag_independently(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| view.dashboard_scene_example(None, "comfortable", cx));
    cx.update(|window, cx| window.draw(cx).clear());
    let customize = cx.debug_bounds("dashboard-customize").unwrap();
    cx.simulate_click(customize.center(), Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());

    let original = cx.debug_bounds("dashboard-widget-weather").unwrap();
    let left = cx.debug_bounds("dashboard-resize-left-weather").unwrap();
    let right = cx.debug_bounds("dashboard-resize-right-weather").unwrap();
    let bottom = cx.debug_bounds("dashboard-resize-bottom-weather").unwrap();
    let corner = cx.debug_bounds("dashboard-resize-corner-weather").unwrap();
    assert_eq!(left.left(), original.left() + px(1.));
    assert_eq!(left.size, right.size);
    assert_eq!(left.top(), right.top());
    assert_eq!(right.size, size(px(12.), original.size.height - px(50.)));
    assert_eq!(bottom.size, size(original.size.width - px(50.), px(12.)));
    assert_eq!(corner.size, size(px(24.), px(24.)));
    assert_eq!(corner.right(), original.right() - px(1.));
    assert_eq!(corner.bottom(), original.bottom() - px(1.));
    assert_eq!(right.bottom(), corner.top());
    assert_eq!(bottom.right(), corner.left());

    let drag = |cx: &mut VisualTestContext, selector: &'static str, dx: f32, dy: f32| {
        let start = cx.debug_bounds(selector).unwrap().center();
        let end = start + gpui::point(px(dx), px(dy));
        cx.simulate_mouse_move(start, None, Modifiers::none());
        cx.simulate_mouse_down(start, gpui::MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(end, Some(gpui::MouseButton::Left), Modifiers::none());
        cx.simulate_mouse_up(end, gpui::MouseButton::Left, Modifiers::none());
        cx.update(|window, cx| window.draw(cx).clear());
        cx.debug_bounds("dashboard-widget-weather").unwrap()
    };
    let wide = drag(cx, "dashboard-resize-right-weather", 240., 75.);
    assert!(wide.size.width > original.size.width);
    assert_eq!(wide.size.height, original.size.height);
    // A left drag must never grow through the left grid boundary.
    assert_eq!(drag(cx, "dashboard-resize-left-weather", -240., 0.), wide);
    let narrow = drag(cx, "dashboard-resize-left-weather", 240., 75.);
    assert_eq!(narrow.size, original.size);
    assert_eq!(narrow.right(), wide.right());
    assert!(narrow.left() > wide.left());
    assert_eq!(narrow.top(), wide.top());
    assert_eq!(drag(cx, "dashboard-resize-left-weather", -240., -75.), wide);
    let tall = drag(cx, "dashboard-resize-bottom-weather", -240., 75.);
    assert_eq!(tall.size, size(wide.size.width, px(460.)));
    assert_eq!(drag(cx, "dashboard-resize-corner-weather", -240., -75.), original);
}

#[gpui::test]
fn dashboard_scene_picker_matches_web_insets(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| view.dashboard_scene_example(None, "compact", cx));
    for width in [1280., 1850.] {
        cx.simulate_resize(size(px(width), px(800.)));
        cx.update(|window, cx| window.draw(cx).clear());
        let weather = cx.debug_bounds("dashboard-widget-weather").unwrap();
        let bar = cx.debug_bounds("weather-search").unwrap();
        let clock = cx.debug_bounds("dashboard-widget-clock").unwrap();
        assert_eq!(weather.size.height, px(280.));
        assert_eq!(clock.size.height, weather.size.height);
        assert_eq!(bar.size.height, px(42.));
        // The web's 20/16 px padding sits inside a 1 px transparent border.
        assert_eq!(bar.origin.x - weather.origin.x, px(21.));
        assert_eq!(weather.bottom() - bar.bottom(), px(17.));
        assert_eq!(weather.right() - bar.right(), px(21.));
    }
}

#[gpui::test]
fn dashboard_scene_forecast_matches_responsive_web_dock(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    for (width, density, expected) in [(1920., "roomy", 188.), (1920., "comfortable", 84.), (1280., "roomy", 299.)] {
        view.update(cx, |view, cx| view.dashboard_scene_example(Some("partly".into()), density, cx));
        cx.simulate_resize(size(px(width), px(800.)));
        cx.update(|window, cx| window.draw(cx).clear());
        let card = cx.debug_bounds("dashboard-widget-weather").unwrap();
        let dock = cx.debug_bounds("weather-dock").unwrap();
        assert_eq!(card.bottom() - dock.bottom(), px(17.));
        assert_eq!(dock.size.height, px(expected), "{width} {density}");
    }
}

#[gpui::test]
fn dashboard_renders_saved_cards_then_empty_layout_on_reopen(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path == "/api/v1/auth/me" {
            let widgets: Vec<_> = ["note", "clock", "todos", "quickAccess", "activity", "liveFeed",
                "scheduled", "weather", "links", "focus", "quests"].iter()
                .map(|id| json!({"id":id,"width":"small"})).collect();
            return ("200 OK", json!({"id":7,"username":"test","settings":{"mobile":{"home":{
                "dashboard":{"widgets":widgets,"notes":"saved note"}
            }}}}));
        }
        ("200 OK", json!({"success":true,"items":[],"code":"invite","rules":{"pointsPerInvite":10}}))
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| view.open_home_by_user(cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
    let note = cx.debug_bounds("dashboard-widget-note").expect("saved note card");
    let clock = cx.debug_bounds("dashboard-widget-clock").expect("saved clock card");
    assert!(note.origin.x < clock.origin.x);
    assert_eq!(note.origin.y, clock.origin.y);
    view.update(cx, |view, _| {
        let state = view.home_dash.as_ref().unwrap();
        assert!(matches!(&state.settings, Fetch::Ready(data) if data.widgets.len() == 11));
    });
    assert!(cx.debug_bounds("empty-add-widget").is_none());
    let customize = cx.debug_bounds("dashboard-customize").unwrap();
    cx.simulate_click(customize.center(), Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    // The year summary is hidden in edit mode, just like Dashboard.tsx.
    // Drag between the actual targets after the editable board has been laid out.
    let edit_note = cx.debug_bounds("dashboard-widget-note").unwrap();
    let edit_clock = cx.debug_bounds("dashboard-widget-clock").unwrap();
    assert_eq!(edit_note.origin.y, edit_clock.origin.y);
    assert!(edit_note.origin.x < edit_clock.origin.x);
    let grip = cx.debug_bounds("dashboard-grip-note").unwrap();
    cx.simulate_mouse_down(grip.center(), gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(edit_clock.center(), Some(gpui::MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(edit_clock.center(), gpui::MouseButton::Left, Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    assert_eq!(cx.debug_bounds("dashboard-widget-note").unwrap().origin, edit_clock.origin);
    assert_eq!(cx.debug_bounds("dashboard-widget-clock").unwrap().origin, edit_note.origin);
    let save = cx.debug_bounds("dashboard-save").unwrap();
    cx.simulate_click(save.center(), Modifiers::none());
    cx.run_until_parked();
    let _empty = view.update(cx, |view, cx| {
        let state = view.home_dash.as_ref().unwrap();
        assert_eq!(state.note_input.read(cx).text(), "saved note");
        assert!(matches!(&state.settings, Fetch::Ready(data) if data.widgets[0].id == "clock" && data.widgets[1].id == "note"));
        view.select_by_user(None, cx);
        assert!(view.home_dash.is_none());
        let empty = MockServer::with_response(|_| ("200 OK", json!({"id":7,"username":"test","settings":{}})));
        view.data_mut().unwrap().session = Arc::new(LocalSession(format!("http://{}", empty.address)));
        view.open_home_by_user(cx);
        empty
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("empty-add-widget").is_some());
    // GPUI retains previously observed debug selectors. Check the current
    // document and input alongside the freshly rendered empty-state button.
    view.update(cx, |view, cx| {
        let state = view.home_dash.as_ref().unwrap();
        assert!(matches!(&state.settings, Fetch::Ready(data) if data.widgets.is_empty()));
        assert!(state.note_input.read(cx).text().is_empty());
    });
}

#[gpui::test]
fn closing_the_active_dm_returns_to_friends_and_dashboard_can_open(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.open_dm_by_user(0, cx);
        assert_eq!(view.active_route(), crate::navigation::Route::Dm("42".into()));
        view.remove_dm_card("42", cx);
        assert_eq!(view.active_route(), crate::navigation::Route::Friends);
        assert!(view.data().unwrap().dms.is_empty());
        view.open_home_by_user(cx);
        assert_eq!(view.active_route(), crate::navigation::Route::Home);
        assert!(view.dashboard_is_open());
    });
}

#[gpui::test]
fn foreground_notifications_render_the_chat_message_preview(cx: &mut TestAppContext) {
    notification_preview(cx, true);
}

#[gpui::test]
fn desktop_notifications_render_the_chat_message_preview(cx: &mut TestAppContext) {
    notification_preview(cx, false);
}

#[gpui::test]
fn dm_muting_keeps_unreads_and_call_state_without_alerts(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.set_toasts_active(true, cx);
        let me = view.data().unwrap().me.id;
        let update = |owner: i64, version: i64, muted: bool| crate::gateway::parse_event(
            "dm_notification_settings_updated", json!({
                "user_id": owner.to_string(), "channel_id": "42",
                "notification_settings": {"notification_level": 1, "muted": muted, "mute_until": 0,
                    "calls_muted": false, "updated_at": version}
            }));
        view.apply(vec![update(me, 20, true), update(me, 10, false), update(me + 1, 30, false)], cx);
        assert!(view.dm_notification_settings("42").muted);
        view.apply(vec![
            crate::gateway::parse_event("message_created", json!({
                "channel_id":"42", "message_id":"903", "content":"hello", "user_id":"9"
            })),
            crate::gateway::parse_event("notification:mention", json!({
                "type":"dm", "channel_id":"42", "message_id":"903", "has_mention":true,
                "author":{"id":"9", "username":"friend"}, "message":{"id":"903", "content":"hello"}
            })),
            crate::gateway::parse_event("call_incoming", json!({
                "channel_id":"42", "call_id":"8", "initiator_id":"9", "call_type":"dm"
            })),
        ], cx);
        assert_eq!(view.unread.channel("42").unread, 1);
        assert!(view.call.incoming.is_none());
        assert!(view.data().unwrap().dms[0].active_call.is_some());
        view.apply(vec![update(me, 21, false)], cx);
        assert!(!view.dm_notification_settings("42").muted);
        assert_eq!(view.dm_notification_settings("42").notification_level, 1);
    });
    cx.update(|_, cx| assert!(!cx.windows().into_iter().any(|w| w.downcast::<jubbio_ui::DesktopNotificationPopup>().is_some())));
}

#[gpui::test]
fn message_notifications_are_suppressed_only_for_the_visible_focused_dm(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.set_toasts_active(true, cx);
        assert!(!view.viewing_message_channel("42"));
        view.open_dm_by_user(0, cx);
        assert!(view.viewing_message_channel("42"));
        view.dm.as_mut().unwrap().pagination.around_history = true;
        assert!(!view.viewing_message_channel("42"));
        view.dm.as_mut().unwrap().pagination.around_history = false;
        assert!(!view.viewing_message_channel("other-dm"));
        view.set_toasts_active(false, cx);
        assert!(!view.viewing_message_channel("42"));
    });
}

#[gpui::test]
fn notification_envelopes_update_badges_and_share_one_popup_with_message_created(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.set_toasts_active(true, cx);
        let mention = json!({
            "guild_id":"548015323203248128", "guild_name":"Tests",
            "channel_id":"569214684536778752", "channel_name":"message-notification",
            "message_id":"653379935817187328", "has_mention":true,
            "author":{"id":"9", "username":"sender", "display_name":"Sender"},
            "message":{"id":"653379935817187328", "content":"@reader"}
        });
        view.apply(vec![crate::gateway::parse_event("notification:mention", mention.clone())], cx);
        let read = view.unread.channel("569214684536778752");
        assert_eq!((read.unread, read.mentions), (1, 1));
        assert_eq!(view.unread.guild("548015323203248128").mentions, 1);
        view.apply(vec![crate::gateway::parse_event("message_created", json!({
            "guild_id":"548015323203248128", "channel_id":"569214684536778752",
            "message_id":"653379935817187328", "content":"@reader", "user_id":"9"
        })), crate::gateway::parse_event("notification:mention", mention)], cx);
        let read = view.unread.channel("569214684536778752");
        assert_eq!((read.unread, read.mentions), (1, 1));
        // Normal notifications also arrive without a message_created subscription.
        view.apply(vec![crate::gateway::parse_event("notification:message", json!({
            "type":"dm", "channel_id":"42", "message_id":"901",
            "author":{"id":"9", "username":"friend"}, "message":{"id":"901", "content":"hello"}
        }))], cx);
        assert_eq!(view.unread.channel("42").unread, 1);
    });
    let popup = cx.update(|_, cx| cx.windows().into_iter()
        .find(|window| window.downcast::<jubbio_ui::DesktopNotificationPopup>().is_some())
        .expect("notification envelopes open the desktop popup while focused"));
    let mut popup = VisualTestContext::from_window(popup, cx);
    popup.update(|window, cx| window.draw(cx).clear());
    assert!(popup.debug_bounds("notification-text-901").is_some());
}

#[gpui::test]
fn late_mention_upgrades_an_unread_message_without_counting_it_twice(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.set_toasts_active(true, cx);
        view.apply(vec![crate::gateway::parse_event("message_created", json!({
            "channel_id":"42", "message_id":"902", "content":"hello", "user_id":"9"
        }))], cx);
        view.apply(vec![crate::gateway::parse_event("notification:mention", json!({
            "channel_id":"42", "message_id":"902", "author":{"id":"9", "username":"friend"},
            "message":{"id":"902", "content":"hello"}
        }))], cx);
        let read = view.unread.channel("42");
        assert_eq!((read.unread, read.mentions), (1, 1));
    });
}

#[gpui::test]
fn direct_chats_require_a_peer_on_open_insert_and_ready(cx: &mut TestAppContext) {
    use crate::app_api::{DMChannel, DMParticipant};
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    let me = view.update(cx, |view, cx| {
        let me = view.data().unwrap().me.id;
        view.open_dm_with(me, cx);
        let stale = DMChannel {
            channel_id: "40".into(),
            participant: Some(DMParticipant { user_id: me, ..Default::default() }),
            ..Default::default()
        };
        view.nav.pending_dm = Some(stale.channel_id.clone());
        assert!(!view.insert_dm(stale, cx));
        assert!(view.nav.pending_dm.is_none());
        assert!(view.dm.is_none());
        view.apply(vec![crate::gateway::GatewayEvent::SnapshotReady {
            core: json!({"private_channels":[
                {"id":"40","type":1,"owner_id":me,"recipients":[{"id":me}]},
                {"id":"41","type":1,"recipients":[]},
                {"id":"42","type":1,"recipients":[{"id":me},{"id":9,"username":"friend"}]},
                {"id":"43","type":4,"owner_id":me,"recipients":[{"id":me}]}
            ]}),
            parts: Default::default(),
        }], cx);
        let channels = &view.data().unwrap().dms;
        assert_eq!(channels.iter().map(|dm| dm.channel_id.as_str()).collect::<Vec<_>>(), ["42", "43"]);
        assert_eq!(channels[0].participant.as_ref().unwrap().user_id, 9);
        assert!(channels[1].is_group);
        me
    });
    cx.run_until_parked();
    assert!(!server.requests.lock().unwrap().contains(&format!("/api/v1/users/{me}/dm")));
}

#[gpui::test]
fn snapshot_reloads_open_dm_without_treating_a_second_click_as_a_reload(cx: &mut TestAppContext) {
    const HISTORY: &str = "/api/v1/dm/42/messages?limit=30";
    let mut requests = 0;
    let server = MockServer::with_response(move |path| {
        if path != HISTORY { return response(path); }
        requests += 1;
        let mut messages = vec![json!({"id":"100","channel_id":"42","content":"Before sleep"})];
        if requests > 1 {
            messages.push(json!({"id":"101","channel_id":"42","content":"While disconnected"}));
        }
        ("200 OK", json!({"messages":messages,"page_info":{}}))
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    let count = || server.requests.lock().unwrap().iter().filter(|path| *path == HISTORY).count();
    view.update(cx, |view, cx| view.open_dm_by_user(0, cx));
    cx.run_until_parked();
    assert_eq!(count(), 1);
    view.update(cx, |view, cx| {
        assert_eq!(view.open_rows().unwrap().len(), 1);
        view.open_dm_by_user(0, cx);
    });
    cx.run_until_parked();
    assert_eq!(count(), 1);
    view.update(cx, |view, cx| {
        view.apply(vec![crate::gateway::GatewayEvent::SnapshotReady {
            core: json!({"private_channels":[
                {"id":"43","type":1,"recipients":[{"id":"8","username":"other"}]},
                {"id":"42","type":1,"recipients":[{"id":"9","username":"friend"}]}
            ]}),
            parts: Default::default(),
        }], cx);
    });
    cx.run_until_parked();
    assert_eq!(count(), 2);
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), Some((None, "42".into())));
        let rows = view.open_rows().unwrap();
        assert_eq!(rows.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["100", "101"]);
    });
}

#[gpui::test]
fn snapshot_fetches_after_the_visible_dm_page_without_losing_history(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path.starts_with("/api/v1/dm/42/messages?") && path.contains("after=99") {
            return ("200 OK", json!({"messages":[{"id":"100","channel_id":"42","content":"Next"}],
                "page_info":{"has_prev":true}}));
        }
        response(path)
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| view.open_dm_by_user(0, cx));
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        let dm = view.dm.as_mut().unwrap();
        dm.messages = Fetch::Ready(vec![crate::app_api::Message {
            id: "99".into(), channel_id: "42".into(), ..Default::default()
        }].into());
        dm.pagination.around_history = true;
        view.apply(vec![crate::gateway::GatewayEvent::SnapshotReady {
            core: json!({"private_channels":[{"id":"42","type":1,"recipients":[{"id":"9","username":"friend"}]}]}),
            parts: Default::default(),
        }], cx);
    });
    cx.run_until_parked();
    view.update(cx, |view, _| {
        assert_eq!(view.open_rows().unwrap().iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["99", "100"]);
    });
}

#[gpui::test]
fn group_decline_preserves_the_connected_call_until_nobody_remains(cx: &mut TestAppContext) {
    use crate::dm_call::{CallInfo, CallStatus};
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| {
        let dm = &mut view.data_mut().unwrap().dms[0];
        dm.is_group = true;
        dm.active_call = Some(json!({"status":"active","participant_ids":[1,2]}));
        view.open_dm_by_user(0, cx);
        view.call.call = Some(CallInfo { id:"3".into(), channel_id:"42".into(), group:true });
        view.call.status = CallStatus::Ongoing;
        view.voice.guild_id = Some(crate::dm_call::call_key("42"));
        view.voice.status = crate::voice::VoiceStatus::Joined;
        view.dm_call_event("call_declined", &json!({"channel_id":"42","call_id":"3","remaining_count":1.0}), cx);
        assert_eq!(view.call.status, CallStatus::Ongoing);
        assert!(view.dm_call_panel(cx).is_some());
        assert!(view.data().unwrap().dms[0].active_call.is_some());
        view.dm_call_event("call_declined", &json!({"channel_id":"43","call_id":"4","remaining_count":0}), cx);
        assert!(view.call.active());
        view.dm_call_event("call_declined", &json!({"channel_id":"42","call_id":"3","remaining_count":0}), cx);
        assert_eq!(view.call.status, CallStatus::Idle);
        assert!(view.data().unwrap().dms[0].active_call.is_none());
    });
}

#[gpui::test]
fn live_dm_does_not_jump_across_a_history_gap_or_ack_unseen_rows(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.data_mut().unwrap().me.id = 145;
        view.open_dm_by_user(0, cx);
        let dm = view.dm.as_mut().unwrap();
        dm.messages = Fetch::Ready(vec![crate::app_api::Message {
            id: "10".into(), channel_id: "42".into(), ..Default::default()
        }].into());
        dm.pagination.around_history = true;
        view.set_toasts_active(true, cx);
        view.apply(vec![crate::gateway::parse_event("message_created", json!({
            "id":"902", "channel_id":"42", "message_id":"902", "content":"hello", "user_id":"9"
        }))], cx);
        view.acknowledge_open_channel(cx);
        let dm = view.dm.as_ref().unwrap();
        assert!(dm.pagination.newer_arrived);
        assert!(matches!(&dm.messages, Fetch::Ready(rows) if rows.len() == 1 && rows[0].id == "10"));
        assert_eq!(view.unread.channel("42").unread, 1);
    });
}

#[gpui::test]
fn live_dm_notifies_while_its_history_is_loading_in_the_background(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.data_mut().unwrap().me.id = 145;
        view.open_dm_by_user(0, cx);
        view.dm.as_mut().unwrap().messages = Fetch::Loading;
        view.set_toasts_active(false, cx);
        view.apply(vec![crate::gateway::parse_event("message_created", json!({
            "content":"As", "created_at":1796774206.0, "flags":0.0, "guild_id":"",
            "id":"653384511999983616", "nonce":"1796774206910421", "participants":["145","1"],
            "author":{"display_name":"Sender", "id":"1", "username":"sender"},
            "channel_id":"42", "expires_at":null, "type":"default", "user_id":1.0,
            "activity_excluded":false
        }))], cx);
        assert_eq!(view.unread.channel("42").unread, 1);
        assert!(matches!(&view.dm.as_ref().unwrap().messages, Fetch::Loading));
    });
    cx.update(|_, cx| assert!(cx.windows().into_iter()
        .any(|window| window.downcast::<jubbio_ui::DesktopNotificationPopup>().is_some())));
}

fn notification_preview(cx: &mut TestAppContext, foreground: bool) {
    let server = MockServer::new();
    let (view, main) = dm_sidebar_fixture(cx, &server);
    let embed = "https://embed.test/notice.png";
    let emoji = crate::chat::emoji::guild_emoji_url("123456789012345678", false);
    main.update(|_, cx| {
        crate::media::seed_test_image(embed, Some((320, 160)), cx);
        crate::media::seed_test_image(&emoji, Some((20, 20)), cx);
        crate::media::seed_test_image(&crate::chat::emoji::twemoji_url("😄"), Some((20, 20)), cx);
    });
    view.update(main, |view, cx| {
        view.set_toasts_active(foreground, cx);
        view.message_banner(
            &crate::app_api::Message {
                id: "174".into(),
                channel_id: "42".into(),
                content: "Hello <:test:123456789012345678> :smile: [Link](https://example.test/)".into(),
                embeds: json!([{"image":{"url":embed,"width":320,"height":160}}]),
                ..Default::default()
            },
            "Sender".into(), "sender".into(), None, None, (None, "42".into()), cx,
        );
    });
    {
        let popup = main.update(|_, cx| cx.windows().into_iter()
            .find(|window| window.downcast::<jubbio_ui::DesktopNotificationPopup>().is_some())
            .expect("desktop notification window"));
        let mut popup = VisualTestContext::from_window(popup, cx);
        popup.update(|window, cx| window.draw(cx).clear());
        // The popup preview is text only (selectable message rows and embeds are chat-only).
        assert!(popup.debug_bounds("notification-text-174").is_some());
        assert!(popup.debug_bounds("message-embed-174-0-image").is_none());
    }
}

#[gpui::test]
fn incoming_dm_replaces_the_typing_label_on_the_next_frame(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, _| {
        view.typing.entry("42".into()).or_default().insert("9".into(), std::time::Instant::now());
    });
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
    assert!(cx.debug_bounds("dm-card-42-typing").is_some());

    view.update(cx, |view, cx| {
        view.set_toasts_active(true, cx);
        let incoming = crate::gateway::parse_event("message_created", json!({
            "channel_id": "42", "message_id": "100", "guild_id": null,
            "user_id": "9", "content": "Anında görünür",
            "created_at": "2026-12-01T12:00:00Z"
        }));
        view.apply(vec![incoming], cx);
        assert!(!view.typing.contains_key("42"));
        assert_eq!(view.data().unwrap().dms[0].last_message.as_ref().unwrap().content, "Anında görünür");
    });
    // GPUI's test context draws dirty views at the end of the update.
    assert!(cx.debug_bounds("dm-card-42-preview").is_some());
}

#[gpui::test]
fn deleted_dm_preview_repaints_before_and_after_the_history_request(cx: &mut TestAppContext) {
    const HISTORY: &str = "/api/v1/dm/42/messages?limit=2";
    let server = MockServer::with_response(|path| {
        if path == HISTORY {
            return ("200 OK", json!({"messages":[
                {"id":"100","channel_id":"42","content":"Deleted","created_at":"2026-12-01T12:00:00Z"},
                {"id":"99","channel_id":"42","content":"Previous","created_at":"2026-12-01T11:59:00Z"}
            ],"page_info":{}}));
        }
        response(path)
    });
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, _| {
        view.data_mut().unwrap().dms[0].last_message = Some(crate::app_api::DMLastMessage {
            id: "100".into(),
            content: "Deleted".into(),
            ..Default::default()
        });
    });
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear();
    });
    assert!(cx.debug_bounds("dm-card-42-preview").is_some());

    view.update(cx, |view, cx| {
        view.apply(vec![crate::gateway::parse_event("message_deleted", json!({
            "channel_id": "42", "guild_id": "", "message_id": "100"
        }))], cx);
    });
    assert!(cx.debug_bounds("dm-card-42-deleted-preview").is_some());

    cx.run_until_parked();
    assert!(server.saw(HISTORY));
    view.update(cx, |view, _| {
        let preview = view.data().unwrap().dms[0].last_message.as_ref().unwrap();
        assert_eq!(preview.id, "99");
        assert_eq!(preview.content, "Previous");
    });
    assert!(cx.debug_bounds("dm-card-42-preview").is_some());
}

fn inbox_item(guild: Option<&str>, channel: &str) -> crate::inbox::Item {
    crate::inbox::Item {
        id: "mention:900".into(),
        kind: "mention",
        title: String::new(),
        body: String::new(),
        avatar: None,
        guild: guild.map(str::to_owned),
        channel: Some(channel.into()),
        message: Some("900".into()),
        created: 0,
        read: false,
        raw: Value::Null,
    }
}

#[gpui::test]
fn moderation_startup_reads_restrictions_before_connecting(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path != "/api/v1/moderation/me" { return response(path); }
        ("200 OK", json!({"success":true,"data":{
            "user_id":"1", "revision":"1", "server_now":"2026-12-01T04:00:00Z", "restricted":true,
            "sanctions":[{"id":"moderation-test","guild_id":"","status":"active","restrictions":["account.suspend"]}]
        }}))
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.realtime.snapshot_ready = false;
        view.moderation_start(cx);
        assert!(!view.moderation_can_connect());
    });
    cx.run_until_parked();
    assert!(server.saw("/api/v1/moderation/me"));
    view.update(cx, |view, _| {
        assert!(!view.moderation_transport_allowed());
        assert!(view.gateway.is_none());
        assert!(!view.realtime.snapshot_ready);
    });
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("moderation-blocking").is_some());
    let actions = cx.debug_bounds("moderation-actions").unwrap();
    let appeal = cx.debug_bounds("moderation-appeal-slot").unwrap();
    assert!(appeal.size.width > px(300.0));
    assert_eq!(appeal.origin.x + appeal.size.width + px(12.0), actions.origin.x);
    cx.simulate_click(actions.center(), Modifiers::none());
    view.update(cx, |view, _| {
        assert!(view.open_menu.as_ref().is_some_and(|menu| matches!(menu.owner, crate::menus::Owner::Restriction)));
    });
}

#[gpui::test]
fn url_channel_click_requires_confirmation_and_never_selects_chat(cx: &mut TestAppContext) {
    const DESTINATION: &str = "https://jubbio.com/invite/example?a=1&b=2#info";
    let server = MockServer::with_response(|path| match path {
        "/api/v1/channels/qa-guild/link/url" => ("200 OK", json!({"url":DESTINATION})),
        "/api/v1/channels/qa-guild/denied/url" => ("403 Forbidden", json!({})),
        "/api/v1/channels/qa-guild/bad/url" => ("200 OK", json!({"url":"javascript:alert(1)"})),
        _ => response(path),
    });
    let (view, cx) = fixture(cx, &server);
    let chat = view.update(cx, |view, cx| {
        let mut rows = categories();
        for id in ["bad", "denied", "link"] {
            rows[0].channels.insert(0, Channel {
                id: id.into(), name: id.into(), channel_type: "url".into(),
                effective_permissions: Some(u64::MAX), ..Default::default()
            });
        }
        view.server.as_mut().unwrap().set_channels(Fetch::Ready(rows));
        let initial = view.open_scope();
        view.open_channel("link".into(), cx);
        view.open_channel_by_user("link".into(), cx);
        assert_eq!(view.open_scope(), initial);
        cx.notify();
        initial
    });
    let draw = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear()
        });
    };
    draw(cx);
    assert!(!server.saw("/api/v1/channels/qa-guild/link/url"));
    for row in ["sidebar-channel-denied", "sidebar-channel-bad", "sidebar-channel-link"] {
        let bounds = cx.debug_bounds(row).expect(row);
        cx.simulate_click(bounds.center(), Modifiers::none());
        draw(cx);
        assert_eq!(cx.debug_bounds("channel-url-address").is_some(), row == "sidebar-channel-link");
        assert!(cx.opened_url().is_none());
        assert_eq!(view.read_with(cx, |view, _| view.open_scope()), chat);
    }
    assert!(server.saw("/api/v1/channels/qa-guild/denied/url"));
    assert!(server.saw("/api/v1/channels/qa-guild/bad/url"));
    cx.simulate_click(gpui::point(px(8.), px(100.)), Modifiers::none());
    draw(cx);
    assert!(cx.opened_url().is_none() && cx.debug_bounds("channel-url-address").is_none());
    let row = cx.debug_bounds("sidebar-channel-link").unwrap();
    cx.simulate_click(row.center(), Modifiers::none());
    draw(cx);
    let open = cx.debug_bounds("channel-url-warning-confirm").unwrap();
    cx.simulate_click(open.center(), Modifiers::none());
    draw(cx);
    assert_eq!(cx.opened_url().as_deref(), Some(DESTINATION));
    assert!(cx.debug_bounds("channel-url-address").is_none());
    assert_eq!(view.read_with(cx, |view, _| view.open_scope()), chat);
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.iter().filter(|path| path.ends_with("/link/url")).count(), 2);
    assert!(!requests.iter().any(|path| path.contains("/link/messages")));
}

#[gpui::test]
fn voice_sidebar_hover_and_context_menu_open_the_channel_chat(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        let mut channels = categories();
        channels[0].channels.insert(0, Channel {
            id: "qa-voice".into(),
            name: "Voice".into(),
            channel_type: "voice".into(),
            effective_permissions: Some(u64::MAX),
            ..Default::default()
        });
        view.server.as_mut().unwrap().set_channels(Fetch::Ready(channels));
        view.server.as_mut().unwrap().channel = Some("qa-voice".into());
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear());
    let row = cx.debug_bounds("sidebar-channel-qa-voice").unwrap();
    assert!(cx.debug_bounds("sidebar-voice-chat-qa-voice").is_none());
    cx.simulate_mouse_move(row.center(), None, Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    let chat = cx.debug_bounds("sidebar-voice-chat-qa-voice").unwrap();
    cx.simulate_click(chat.center(), Modifiers::none());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("floating-voice-chat").is_some());
    view.update(cx, |view, cx| {
        assert!(view.voice.panel.chat_open);
        assert_eq!(view.voice.status, crate::voice::VoiceStatus::Idle);
        view.voice.panel.chat_open = false;
        view.set_toasts_active(true, cx);
        assert!(!view.viewing_message_channel("qa-voice"));
        view.voice.panel.chat_open = true;
        assert!(view.viewing_message_channel("qa-voice"));
        view.voice.panel.chat_open = false;
        cx.notify();
    });

    cx.simulate_mouse_down(row.center(), gpui::MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(row.center(), gpui::MouseButton::Right, Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    cx.simulate_keystrokes("down enter");
    cx.run_until_parked();
    view.update(cx, |view, _| assert!(view.voice.panel.chat_open));
}

#[gpui::test]
fn leaving_guild_with_an_image_and_custom_emoji_removes_its_rail_row(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    let image = "https://cdn.jubbio.com/test/leave-guild.png";
    let emoji = crate::chat::emoji::guild_emoji_url("123456789012345678", false);
    cx.update(|_, cx| {
        crate::media::seed_test_image(image, Some((320, 160)), cx);
        crate::media::seed_test_image(&emoji, Some((20, 20)), cx);
    });
    view.update(cx, |view, cx| {
        let guilds = &mut view.data_mut().unwrap().guilds;
        guilds[0].name = "Media guild".into();
        guilds[0].is_owner = Some(false);
        guilds.push(crate::app_api::GuildSummary {
            id: "qa-other".into(),
            name: "Other guild".into(),
            ..Default::default()
        });
        *view.open_rows_mut().unwrap() = vec![crate::app_api::Message {
            id: "900".into(),
            channel_id: "qa-lobby".into(),
            guild_id: "qa-guild".into(),
            author_id: "42".into(),
            content: "Picture <:test:123456789012345678>".into(),
            created_at: "2026-11-29T12:00:00Z".into(),
            embeds: json!([{"image":{"url":image,"width":320,"height":160}}]),
            ..Default::default()
        }];
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("message-body-900").is_some());
    assert!(cx.debug_bounds("message-embed-900-0-image").is_some());
    view.update(cx, |view, _| {
        assert!(view.rail_rows_with(&Default::default()).iter().any(|row| {
            matches!(row, crate::rail::Row::Server { name, .. } if name == "Media guild")
        }));
    });
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.open_rail_menu(0, gpui::point(px(48.0), px(180.0)), window, cx);
            let open = view.open_menu.take().unwrap();
            view.rail_picked("qa-guild".into(), 0, "leave", &open.menu, cx);
        });
        window.draw(cx).clear();
    });
    let confirm = cx.debug_bounds("leave-server-confirm").expect("leave confirmation");
    cx.simulate_click(confirm.center(), Modifiers::none());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());

    assert!(server.saw("/api/v1/guilds/qa-guild/leave"));
    view.update(cx, |view, _| {
        assert_eq!(view.active_route(), crate::navigation::Route::Friends);
        assert!(view.open_rows().is_none());
        assert_eq!(view.data().unwrap().guilds.iter().map(|guild| guild.id.as_str()).collect::<Vec<_>>(), ["qa-other"]);
        let rail = view.rail_rows_with(&Default::default());
        let names = rail.iter().filter_map(|row| match row {
            crate::rail::Row::Server { name, .. } => Some(name.as_str()),
            _ => None,
        }).collect::<Vec<_>>();
        assert_eq!(names, ["Other guild"]);
    });
}

#[gpui::test]
fn losing_guild_membership_preserves_another_open_guild_and_clears_the_active_one(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        let open = view.server.as_ref().unwrap().guild;
        let retained = view.data().unwrap().guilds[open].id.clone();
        view.data_mut().unwrap().guilds.insert(open, crate::app_api::GuildSummary {
            id: "removed-guild".into(),
            name: "Removed guild".into(),
            ..Default::default()
        });
        view.server.as_mut().unwrap().guild += 1;
        view.selected = Some(open + 1);
        let current = view.active_route();
        view.apply(vec![crate::gateway::parse_event("guild_deleted", serde_json::json!({ "guild_id": "removed-guild" }))], cx);
        assert_eq!(view.active_route(), current);
        assert_eq!(view.selected, Some(open));

        let me = view.data().unwrap().me.id;
        let removed = crate::gateway::parse_event("member_left", serde_json::json!({
            "guild_id": retained,
            "user_id": me
        }));
        view.apply(vec![removed], cx);
        assert!(view.server.is_none());
        assert_eq!(view.active_route(), crate::navigation::Route::Friends);
        assert!(!view.data().unwrap().guilds.iter().any(|guild| guild.id == retained));
    });
}

#[gpui::test]
fn inbox_filter_accepts_clicks_below_the_panel(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    // The popover anchors to the inbox button painted in the preceding frame.
    cx.update(|window, cx| window.draw(cx).clear());
    view.update(cx, |view, cx| {
        view.inbox.open = true;
        view.inbox.filter = "mention";
        // A compact loading panel lets the last option extend past its edge.
        // A loaded mentions panel also contains the archive controls.
        view.inbox.mentions.busy = true;
        view.inbox.loading = true;
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear());
    let filter = cx.debug_bounds("inbox-filter").unwrap();
    cx.simulate_click(filter.center(), Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    let panel = cx.debug_bounds("inbox-panel").unwrap();
    let list = cx.debug_bounds("select-content").unwrap();
    let last = gpui::point(list.center().x, list.bottom() - px(16.0));
    assert!(!panel.contains(&last));
    cx.simulate_click(last, Modifiers::none());
    view.update(cx, |view, _| {
        assert!(view.inbox.open);
        assert_eq!(view.inbox.filter, "app");
        assert!(!view.inbox.mentions.busy);
    });
    cx.update(|window, cx| window.draw(cx).clear());
    // The same point must now dismiss the inbox since the list has closed.
    cx.simulate_click(last, Modifiers::none());
    view.update(cx, |view, _| assert!(!view.inbox.open));
}

#[gpui::test]
fn inbox_badge_then_open_has_one_request_per_phase_and_no_history_fanout(cx: &mut TestAppContext) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let phases = calls.clone();
    let server = MockServer::with_request(move |path, body| {
        if path != "/api/v1/users/@me/inbox" {return response(path)}
        let count_only = body["count_only"].as_bool().expect("inbox mode");
        phases.lock().unwrap().push(count_only);
        if count_only {return ("200 OK", json!({"count": 20}))}
        let items = (1..=20).map(|n| json!({"kind":"mention","raw":{
            "id":n.to_string(),"message_id":n.to_string(),"channel_id":"100",
            "content":"Sample", "created_at":chrono::Utc::now().to_rfc3339()
        }})).collect::<Vec<_>>();
        ("200 OK",json!({"count":20,"items":items,"markers":{},"cursors":{}}))
    });
    let (view, cx) = fixture(cx, &server);
    let paint = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, app| {window.refresh(); window.draw(app).clear();});
    };
    view.update(cx, |view, cx| {
        view.refresh_inbox(false, cx);
        view.refresh_inbox(false, cx);
    });
    paint(cx);
    assert_eq!(*calls.lock().unwrap(), [true]);
    view.update(cx, |view, cx| {
        assert_eq!(view.inbox.count, Some(20));
        assert!(view.inbox.rows.is_empty() && view.inbox.mentions.rows.is_empty());
        view.toggle_inbox(cx);
    });
    paint(cx);
    view.update(cx, |view, cx| {
        assert_eq!(view.inbox.mentions.rows.len(), 20);
        assert!(!view.inbox.error);
        view.inbox_menu_picked("filter:all", cx);
        view.inbox_menu_picked("filter:mention", cx);
        view.toggle_inbox(cx);
        view.toggle_inbox(cx);
    });
    paint(cx);
    assert_eq!(*calls.lock().unwrap(), [true,false]);
    let requests = server.requests.lock().unwrap();
    assert!(!requests.iter().any(|p| ["around=", "/unreads?", "/mentions?", "/inbox-bootstrap", "/apps/inbox"].iter().any(|part| p.contains(part))), "{requests:?}");
}

#[gpui::test]
fn inbox_ignores_late_badge_and_does_not_retry_a_rate_limit_on_render(cx: &mut TestAppContext) {
    let server = MockServer::with_request(move |path, body| {
        if path != "/api/v1/users/@me/inbox" {return response(path)}
        if body["count_only"] == true {
            ("200 OK", json!({"count":77}))
        } else {
            ("429 Too Many Requests", json!({"error":"rate limited"}))
        }
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.inbox.count = Some(3);
        view.refresh_inbox(false, cx);
        view.toggle_inbox(cx);
    });
    for _ in 0..4 {
        cx.run_until_parked();
        cx.update(|window, app| {window.refresh(); window.draw(app).clear();});
    }
    view.update(cx, |view, _| {
        assert!(view.inbox.open && view.inbox.error && !view.inbox.loading);
        assert_eq!(view.inbox.count, Some(3));
    });
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.iter().filter(|p| *p == "/api/v1/users/@me/inbox").count(), 2);
    assert!(!requests.iter().any(|p| p.contains("inbox-bootstrap") || p.contains("around=")));
}

#[gpui::test]
fn inbox_mention_archive_controls_switch_history_without_changing_the_badge(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path.starts_with("/api/v1/users/@me/mentions?") {
            let mentions = if path.contains("filter=all") {
                vec![json!({"guild_id":"qa-guild","channel_id":"qa-chat","message_id":"900",
                    "content":"Read mention","read":true,
                    "created_at":chrono::Utc::now().timestamp_millis() - 120 * 86_400_000_i64})]
            } else {
                Vec::new()
            };
            return ("200 OK", json!({"mentions":mentions}));
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    let paint = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, app| { window.refresh(); window.draw(app).clear(); });
    };
    paint(cx);
    let initial = view.update(cx, |view, _| {
        view.inbox.open = true;
        view.inbox.filter = "mention";
        view.inbox.rows.push(crate::inbox::mention_item(json!({
            "guild_id":"qa-guild", "channel_id":"qa-chat", "message_id":"901",
            "read":false, "created_at":chrono::Utc::now().timestamp_millis()
        })));
        view.inbox_unread_mentions();
        view.display_inbox().iter().filter(|item| !item.read).count()
    });
    assert!(initial > 0);
    paint(cx);
    for (selector, all) in [("messageTools.all", true), ("messageTools.unread", false)] {
        let pos = cx.debug_bounds(selector).expect("archive button").center();
        cx.simulate_click(pos, Modifiers::none());
        paint(cx);
        view.update(cx, |view, _| {
            let archive = &view.inbox.mentions;
            assert!(view.inbox.open && !archive.busy && !archive.failed);
            assert_eq!(archive.all, all);
            assert_eq!(archive.rows.len(), 1);
            assert!(archive.rows.iter().all(|item| item.read == all));
            assert_eq!(view.display_inbox().iter().filter(|item| !item.read).count(), initial);
        });
    }
    let requests = server.requests.lock().unwrap();
    assert_eq!(requests.iter().filter(|path| path.contains("/mentions?") && path.contains("filter=all")).count(), 1);
    assert_eq!(requests.iter().filter(|path| path.contains("/mentions?") && path.contains("filter=unread")).count(), 0);
}

#[gpui::test]
fn inbox_jumps_across_guilds_and_loads_the_old_message(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.inbox.open = true;
        view.data_mut().unwrap().guilds.push(crate::app_api::GuildSummary {
            id: "qa-other".into(),
            name: "Other guild".into(),
            is_owner: Some(true),
            ..Default::default()
        });
        view.inbox_jump(inbox_item(Some("qa-other"), "qa-chat"), cx);
        assert!(!view.inbox.open);
    });
    settle(&view, cx, Some("qa-other"), "qa-chat");
    assert!(server.saw("/api/v1/guilds/qa-other/channels/qa-chat/messages?limit=30&around=900"));
}

#[gpui::test]
fn inbox_jumps_to_a_dm_from_a_guild(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| view.inbox_jump(inbox_item(None, "100"), cx));
    settle(&view, cx, None, "100");
    assert!(server.saw("/api/v1/dm/100/messages?limit=30&around=900"));
}

#[gpui::test]
fn unavailable_destination_does_not_jump_in_the_previous_channel(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.inbox_jump(inbox_item(Some("qa-guild"), "deleted-channel"), cx)
    });
    cx.run_until_parked();
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), Some((Some("qa-guild".into()), "qa-lobby".into())));
        assert!(view.server.as_ref().unwrap().pagination.jump.is_none());
    });
    assert!(!server.saw("/api/v1/guilds/qa-guild/channels/qa-lobby/messages?limit=30&around=900"));
}

#[gpui::test]
fn moderation_history_opens_the_target_even_when_no_channel_is_open(cx: &mut TestAppContext) {
    let server = MockServer::with_response(|path| {
        if path.starts_with("/api/v1/guilds/qa-guild/search?") && path.contains("moderation_history=true") {
            return ("200 OK", json!({"messages":[{"message":{
                "id":"900","guild_id":"qa-guild","channel_id":"qa-chat","content":"Target",
                "author":{"id":42,"username":"example"}
            }}]}));
        }
        response(path)
    });
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.server.as_mut().unwrap().channel = None;
        view.open_guild_member_moderation("qa-guild".into(), 42, cx);
    });
    cx.run_until_parked();
    view.update(cx, |view, cx| {
        view.mod_jump_to("qa-chat".into(), "900".into(), cx);
        assert!(view.message_ui.moderation.is_none());
    });
    settle(&view, cx, Some("qa-guild"), "qa-chat");
    assert!(server.saw("/api/v1/guilds/qa-guild/channels/qa-chat/messages?limit=30&around=900"));
}

#[gpui::test]
fn pinned_message_jump_loads_history_outside_the_visible_page(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.message_pins.open = true;
        view.message_pins.scope = view.open_scope();
        view.jump_from_pins("900".into(), cx);
        assert!(!view.message_pins.open);
    });
    settle(&view, cx, Some("qa-guild"), "qa-lobby");
    assert!(server.saw("/api/v1/guilds/qa-guild/channels/qa-lobby/messages?limit=30&around=900"));
    assert!(cx.debug_bounds("jump-to-latest-message").is_none());
    assert!(!server.saw("/api/v1/guilds/qa-guild/channels/qa-lobby/messages?limit=30&after=900"));
}

#[gpui::test]
fn search_result_click_opens_the_other_channel_and_reveals_the_message(cx: &mut TestAppContext) {
    use crate::rest::search::{SearchMessage, SearchResponse, SearchResultItem};

    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        let search = &mut view.message_search;
        search.search_open = true;
        search.search_list.reset(1);
        search.search = Some(Fetch::Ready(crate::chat::search::SearchResults::from_page(
            SearchResponse {
                total_count: 1,
                messages: vec![SearchResultItem {
                    message: SearchMessage {
                        id: "900".into(),
                        channel_id: "qa-chat".into(),
                        content: "Target".into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }],
            },
        )));
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear());
    let row = cx.debug_bounds("search-result-900").unwrap();
    cx.simulate_click(row.center(), Modifiers::none());
    settle(&view, cx, Some("qa-guild"), "qa-chat");
    view.update(cx, |view, _| assert!(!view.search_visible()));
}

#[gpui::test]
fn channel_sidebar_scroll_keeps_the_current_channel_selected(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    cx.update(|window, cx| window.draw(cx).clear());
    let list = view.update(cx, |view, cx| {
        let state = view.server.as_mut().unwrap();
        let Fetch::Ready(categories) = &state.channels else { panic!("expected channel list") };
        let mut categories = categories.clone();
        categories[0].channels.extend((0..100).map(|index| Channel {
            id: format!("scroll-channel-{index}"),
            name: format!("Channel {index}"),
            channel_type: "text".into(),
            effective_permissions: Some(u64::MAX),
            ..Default::default()
        }));
        state.set_channels(Fetch::Ready(categories));
        cx.notify();
        state.channels_list.clone()
    });
    cx.update(|window, cx| window.draw(cx).clear());
    let (selected, cached_rows) = view.update(cx, |view, _| {
        (view.open_scope(), view.server.as_ref().unwrap().sidebar_rows.as_ptr())
    });
    assert!(list.item_count() >= 100);
    let before = list.logical_scroll_top();
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: list.viewport_bounds().center(),
        delta: gpui::ScrollDelta::PreciseLines(gpui::point(0.0, -0.75)),
        modifiers: Modifiers::none(),
        touch_phase: gpui::TouchPhase::Moved,
    });
    let after = list.logical_scroll_top();
    assert_eq!(after.item_ix, before.item_ix);
    assert!(after.offset_in_item > before.offset_in_item);
    cx.update(|window, cx| window.draw(cx).clear());
    view.update(cx, |view, _| {
        assert_eq!(view.open_scope(), selected);
        assert_eq!(view.server.as_ref().unwrap().sidebar_rows.as_ptr(), cached_rows);
    });
}

#[gpui::test]
fn forum_next_page_adds_cards_without_removing_the_first_page(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| view.open_forum_channel("qa-forum".into(), cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
    view.update(cx, |view, _| {
        let forum = view.server.as_ref().unwrap().forum.as_ref().unwrap();
        let Fetch::Ready(rows) = &forum.posts else { panic!("expected first forum page") };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "qa-post");
    });
    let button = cx.debug_bounds("forum-next-page").expect("next page button");
    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
    view.update(cx, |view, _| {
        let forum = view.server.as_ref().unwrap().forum.as_ref().unwrap();
        let Fetch::Ready(rows) = &forum.posts else { panic!("expected forum posts") };
        assert_eq!(rows.iter().map(|post| post.id.as_str()).collect::<Vec<_>>(), ["qa-post", "qa-next-post"]);
    });
    assert!(server.requests.lock().unwrap().iter().any(|path|
        path.starts_with("/api/v1/channels/qa-guild/qa-forum/forum/posts?") && path.contains("page=2")));
}

#[gpui::test]
fn forum_virtual_list_materializes_far_cards_on_demand(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| view.open_forum_channel("qa-forum".into(), cx));
    cx.run_until_parked();
    let list = view.update(cx, |view, cx| {
        let forum = view.server.as_mut().unwrap().forum.as_mut().unwrap();
        let Fetch::Ready(rows) = &mut forum.posts else { panic!("expected first forum page") };
        let template = rows[0].clone();
        rows.extend((1..96).map(|index| {
            let mut post = template.clone();
            post.id = format!("virtual-{index}");
            post
        }));
        cx.notify();
        forum.list_scroll.clone()
    });
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("forum-card-qa-post").is_some());
    assert!(cx.debug_bounds("forum-card-virtual-90").is_none());
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: list.viewport_bounds().center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-320.0))),
        modifiers: Modifiers::none(),
        touch_phase: gpui::TouchPhase::Moved,
    });
    assert!(list.logical_scroll_top().item_ix > 0);
    list.scroll_to(gpui::ListOffset { item_ix: 91, offset_in_item: px(0.0) });
    view.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("forum-card-virtual-90").is_some());
}

#[gpui::test]
fn forum_toolbar_search_filters_sort_status_and_layout_choices(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| view.open_forum_channel("qa-forum".into(), cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
    let toolbar = cx.debug_bounds("forum-filter-open").expect("forum toolbar");
    cx.simulate_click(toolbar.center(), Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("sort:most_votes").is_some());
    let before = cx.debug_bounds("forum-filter-panel").expect("unfiltered forum options");
    // GPUI keeps the most recent debug bounds for each selector even after that row is removed.
    // The still-mounted panel and the gallery row must both be laid out at their filtered sizes.
    let gallery_before = cx.debug_bounds("layout:gallery").expect("gallery layout option");
    let input = cx.debug_bounds("forum-filter-input").expect("forum filter input");
    cx.simulate_click(input.center(), Modifiers::none());
    cx.update(|window, cx| window.draw(cx).clear());
    cx.simulate_input(&crate::i18n::tr("forum.layout.gallery").to_lowercase());
    cx.update(|window, cx| window.draw(cx).clear());
    let after = cx.debug_bounds("forum-filter-panel").expect("filtered forum options");
    let gallery_after = cx.debug_bounds("layout:gallery").expect("filtered gallery result");
    assert!(after.size.height < before.size.height);
    assert!(gallery_after.top() - after.top() < gallery_before.top() - before.top());
}

#[gpui::test]
fn forum_sidebar_opens_the_requested_topic_in_its_thread(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.nav = crate::navigation::History::starting_at(crate::navigation::Route::Guild("qa-guild".into(), Some("qa-forum".into())));
        view.open_sidebar_thread("qa-forum".into(), "qa-post".into(), cx)
    });
    cx.run_until_parked();
    view.update(cx, |view, _| {
        let forum = view.server.as_ref().unwrap().forum.as_ref().unwrap();
        assert_eq!(forum.channel, "qa-forum");
        assert_eq!(forum.post.as_ref().unwrap().id, "qa-post");
        assert!(forum.expanded);
        assert_eq!(view.open_scope(), Some((Some("qa-guild".into()), "qa-thread".into())));
    });
    assert!(server.saw("/api/v1/channels/qa-guild/qa-forum/forum/posts/qa-post"));
    view.update(cx, |view, cx| {
        assert!(view.can_go(false));
        view.nav_step(false, cx);
        assert!(!view.server.as_ref().unwrap().forum.as_ref().unwrap().expanded);
        view.nav_step(true, cx);
        assert!(view.server.as_ref().unwrap().forum.as_ref().unwrap().expanded);
    });
}

#[gpui::test]
fn unsubscribed_topic_mentions_stay_visible_when_the_forum_is_open(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.status = 2;
        // The first notice carries only the thread ID, which the read-state lookup resolves.
        // The second includes the forum context in the event itself.
        let notice = |data| crate::gateway::parse_event("notification:mention", data);
        view.apply(vec![
            notice(json!({"guild_id":"qa-guild", "channel_id":"qa-thread", "message_id":"901", "author":{"id":42,"username":"Ada"}, "message":{"content":"Hello"}})),
            notice(json!({"guild_id":"qa-guild", "channel_id":"qa-other-thread", "message_id":"902", "author":{"id":42,"username":"Ada"}, "message":{"content":"Hello"}, "forum_channel_id":"qa-forum", "thread_channel_id":"qa-other-thread", "post_id":"qa-other-post"})),
        ], cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(server.saw("/api/v1/channels/qa-guild/qa-forum/forum/read-states?before=800"));
    assert!(cx.debug_bounds("sidebar-channel-mention-qa-forum-2-false").is_some());

    view.update(cx, |view, cx| view.open_forum_channel_by_user("qa-forum".into(), cx));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("sidebar-channel-mention-qa-forum-2-true").is_some());

    view.update(cx, |view, cx| {
        view.apply(vec![crate::gateway::parse_event("message_ack", json!({"channel_id":"qa-thread", "user_id":"1"}))], cx);
        assert_eq!(view.unread.channel("qa-thread").mentions, 0);
        assert_eq!(view.unread.channel("qa-other-thread").mentions, 1);
    });
    cx.update(|window, cx| window.draw(cx).clear());
    assert!(cx.debug_bounds("sidebar-channel-mention-qa-forum-1-true").is_some());
}

#[gpui::test]
fn inbox_resolves_an_unloaded_forum_topic_before_jumping_to_its_message(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.inbox_jump(inbox_item(Some("qa-guild"), "qa-thread"), cx)
    });
    settle(&view, cx, Some("qa-guild"), "qa-thread");
    view.update(cx, |view, _| {
        let forum = view.server.as_ref().unwrap().forum.as_ref().unwrap();
        assert_eq!(forum.post.as_ref().unwrap().id, "qa-post");
    });
    assert!(server.saw("/api/v1/channels/qa-guild/qa-forum/forum/read-states?before=800"));
    assert!(server.saw("/api/v1/guilds/qa-guild/channels/qa-thread/messages?limit=30&around=900"));
    assert!(!server.saw("/api/v1/guilds/qa-guild/channels/qa-forum/messages?limit=30&around=900"));
}

#[gpui::test]
fn three_people_typing_stay_inside_the_channel_row(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.status = 2;
        for id in ["7", "8", "9"] {
            view.stores.users.insert(id.into(), json!({"id": id, "username": format!("user{id}")}));
            view.typing.entry("qa-chat".into()).or_default().insert(id.into(), std::time::Instant::now());
        }
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear());
    let row = cx.debug_bounds("sidebar-channel-qa-chat").unwrap();
    let typing = cx.debug_bounds("sidebar-typing-qa-chat").unwrap();
    assert!(typing.right() <= row.right(), "typing {typing:?} leaves the row {row:?}");
    // three dots and their gaps (13), the gap to the faces (4) and the overlapping faces (36)
    assert_eq!(typing.size.width, gpui::px(53.0));
}

#[gpui::test]
fn reading_a_channel_moves_the_read_marker_and_leaving_it_drops_the_divider(cx: &mut TestAppContext) {
    let server = MockServer::new();
    let (view, cx) = dm_sidebar_fixture(cx, &server);
    view.update(cx, |view, cx| {
        view.stores.set_read("42", &json!({"last_read_message_id":"10"}));
        view.acknowledge(None, "42".into(), "90".into(), cx);
        assert_eq!(view.stores.reads["42"].last_read.as_deref(), Some("90"));
        // a new message after that reading: the divider of the next visit starts after what was read
        view.unread.message("42", None, false);
        assert_eq!(view.unread_marker_context("42"), Some(Some(90)));

        view.open_dm_by_user(0, cx);
        view.stores.mark_new_messages("42", "95");
        view.drop_left_message_marker();
        assert!(view.stores.new_message_markers.contains_key("42"));
        view.dm = None;
        view.drop_left_message_marker();
        assert!(!view.stores.new_message_markers.contains_key("42"));
    });
}
