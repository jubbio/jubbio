//! Native host of an app channel (`AppChannelView.tsx`): the application runs in a sandboxed iframe of a host page
//! (`tools/app-host.js`, the web's `bridgeHost.ts`) shown in a WebView laid over the app area. The page forwards the
//! bridge calls to the client over `window.ipc`; this module queues them for `app_channel.rs` and runs the answers.
//!
//! Windows hosts the view in an owned popup next to the video player (same host thread, own slot); macOS embeds it in
//! the window and Linux (X11) lays a GTK window over it. Wayland has no app host: the channel keeps its placeholder.
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

/// What the host page reports.
pub(crate) enum Event {
    /// A bridge call (`rpc` of `AppChannelView`'s `AppBridgeHost`).
    Rpc { session: u64, id: String, method: String, params: Value },
    /// The page gave up on a call (its signal aborted).
    Abort { session: u64, id: String },
    /// The iframe finished loading.
    Loaded(u64),
    /// The app's hello was accepted and the port attached.
    Attached(u64),
    Trace(String),
    /// An event of the channel transport (`document_changed`, `rooms_changed`, `status`, `clock`).
    Channel { session: u64, name: String, data: Value },
    /// The transport thread needs the ticket of a fresh launch.
    NeedCredentials(u64),
}

static EVENTS: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());
/// What the host page of a session is served from.
struct Page {
    /// The inline config (JSON, already escaped for a script).
    config: String,
    /// Per-session secret the host page puts on every call: the app's own frame can reach `window.ipc` on some
    /// platforms (WebKitGTK reports the top-level URL for it), so the sender URL alone cannot prove who called.
    secret: String,
}

static PAGES: Mutex<Option<HashMap<u64, Page>>> = Mutex::new(None);
/// Sessions whose first rejected call was already logged (no log flooding by a misbehaving frame).
static REJECTED: Mutex<Option<HashSet<u64>>> = Mutex::new(None);

pub(crate) fn trace_enabled() -> bool {
    std::env::var_os("JUBBIO_TRACE_APP").is_some()
}

/// A milestone of the app view: always printed, so a view that does not appear can be diagnosed.
pub(crate) fn note(text: impl AsRef<str>) {
    eprintln!("app: {}", text.as_ref());
}

pub(crate) fn trace(text: impl AsRef<str>) {
    if trace_enabled() {
        eprintln!("app: {}", text.as_ref());
    }
}

pub(crate) fn emit(event: Event) {
    EVENTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push_back(event);
}

/// The events since the last call (main thread).
pub(crate) fn drain() -> Vec<Event> {
    EVENTS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).drain(..).collect()
}

/// 256 random bits as hex (needs no escaping inside the page).
fn new_secret() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Registers what the host page of `session` shows (the page is served from this registry). Every registration gets a
/// fresh secret.
pub(crate) fn register(session: u64, entry_url: &str, title: &str, context: &Value) {
    let secret = new_secret();
    let config = json!({ "entryUrl": entry_url, "context": context, "title": title, "trace": trace_enabled(), "k": secret });
    // `<` never appears raw inside the inline script
    let json = config.to_string().replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029");
    PAGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(session, Page { config: json, secret });
    if let Some(rejected) = REJECTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_mut() {
        rejected.remove(&session);
    }
}

pub(crate) fn unregister(session: u64) {
    if let Some(pages) = PAGES.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_mut() {
        pages.remove(&session);
    }
    if let Some(rejected) = REJECTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_mut() {
        rejected.remove(&session);
    }
}

/// Equality without an early exit on the first differing byte.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |diff, (x, y)| diff | (x ^ y)) == 0
}

/// Logs the first rejected call of a session only.
fn reject(session: u64, why: &str) {
    let first = REJECTED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get_or_insert_with(HashSet::new)
        .insert(session);
    if first {
        note(format!("dropped a call to session {session}: {why} (further ones are not logged)"));
    }
}

/// The bridge methods of the web's `APP_METHODS`.
const METHODS: [&str; 16] = [
    "context.get", "rooms.list", "rooms.create", "rooms.join", "rooms.leave", "rooms.close", "rooms.delete",
    "rooms.command", "documents.get", "documents.update", "jobs.list", "jobs.create", "jobs.delete",
    "notifications.send", "voice.join", "voice.leave",
];

/// A call id as the host page makes them: `r` and digits.
fn valid_id(id: &str) -> bool {
    id.len() > 1 && id.len() <= 24 && id.starts_with('r') && id[1..].bytes().all(|byte| byte.is_ascii_digit())
}

/// Turns the body of a call into an event: only a known shape from a sender that knows the session secret passes.
fn parse_call(session: u64, secret: &str, body: &str) -> Result<Option<Event>, &'static str> {
    let message: Value = serde_json::from_str(body).map_err(|_| "not JSON")?;
    if !message["k"].as_str().is_some_and(|given| constant_time_eq(given.as_bytes(), secret.as_bytes())) {
        return Err("wrong secret");
    }
    let id = || message["id"].as_str().filter(|id| valid_id(id)).map(str::to_owned).ok_or("bad id");
    Ok(match message["t"].as_str().ok_or("no kind")? {
        "rpc" => {
            let method = message["method"].as_str().filter(|method| METHODS.contains(method)).ok_or("unknown method")?;
            if !message["params"].is_object() {
                return Err("params is not an object");
            }
            Some(Event::Rpc { session, id: id()?, method: method.to_owned(), params: message["params"].clone() })
        }
        "abort" => Some(Event::Abort { session, id: id()? }),
        "loaded" => Some(Event::Loaded(session)),
        "attached" => Some(Event::Attached(session)),
        // diagnostics only: nothing the app can reach should fill the log
        "trace" => trace_enabled().then(|| Event::Trace(message["text"].as_str().unwrap_or_default().chars().take(512).collect())),
        _ => return Err("unknown kind"),
    })
}

/// Handles a call that came from the host page URL: checks the secret and the shape, then queues the event.
fn accept(session: u64, body: &str) {
    let secret = PAGES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .and_then(|pages| pages.get(&session))
        .map(|page| page.secret.clone());
    let Some(secret) = secret else { return reject(session, "no such session") };
    match parse_call(session, &secret, body) {
        Ok(Some(event)) => emit(event),
        Ok(None) => {}
        Err(why) => reject(session, why),
    }
}

fn page_html(session: u64) -> Option<String> {
    let config = PAGES.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_ref()?.get(&session)?.config.clone();
    Some(format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"referrer\" content=\"no-referrer\">\
         <style>html,body{{margin:0;height:100%;background:transparent;overflow:hidden}}\
         iframe{{border:0;width:100%;height:100%;display:block}}</style></head>\
         <body><iframe id=\"app\"></iframe>\
         <script>window.__JB_CONFIG={config};</script><script>{}</script></body></html>",
        include_str!("../../tools/app-host.js")
    ))
}

/// What the view may navigate to on macOS and Linux. Their engines ask for every frame, the app's own iframe
/// included (WebView2 asks only for the top page), so web addresses have to pass. The sandbox of the iframe keeps
/// it from moving the host page, and a call to the client still needs the secret of that page.
#[cfg(any(not(windows), test))]
fn frame_may_load(target: &str) -> bool {
    ["https://", "about:", "blob:", "data:"].iter().any(|scheme| target.starts_with(scheme))
}

// ---------------------------------------------------------------------------
// Windows: the view on the shared video host thread
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub(super) use imp::{follow_owner, run, AppCmd};
#[cfg(all(test, windows))]
pub(crate) use imp::open_projection_test;
#[cfg(windows)]
pub(crate) use imp::{close, eval, finish_frame, park, place, projection, reply, reply_void};

#[cfg(windows)]
mod imp {
    use super::{accept, note, page_html, trace};
    use crate::video::{
        bounds, create_popup, destroy_popup, move_popup, sync_popup, Cmd, Corners, Frame, Hwnd, CUTS,
    };
    use gpui::{Bounds, Pixels, Window};
    use serde_json::Value;
    use std::borrow::Cow;
    use std::cell::RefCell;
    use wry::http::Response;
    use wry::{WebView, WebViewBuilder};
    use crate::voice::social::projection::{Event as ProjectionEvent, Projection};

    const HOST: &str = "jubbioapp.localhost";

    pub(crate) enum AppCmd {
        Show { owner: isize, session: u64, rect: Frame, cuts: Vec<Frame>, visible: bool },
        Park,
        Close,
        Eval(u64, String),
        Projection(u64, ProjectionEvent),
    }

    struct AppView {
        session: u64,
        projection: Option<Projection>,
        view: WebView,
        hwnd: isize,
        owner: isize,
        rect: Frame,
        cuts: Vec<Frame>,
        corners: Corners,
        visible: bool,
    }

    thread_local! {
        static APP: RefCell<Option<AppView>> = const { RefCell::new(None) };
    }
    thread_local! {
        static LAST: RefCell<Option<(u64, Frame, Vec<Frame>, bool)>> = const { RefCell::new(None) };
        /// `place` ran in this frame: a frame without it hides the view (the channel page is not painted).
        static PLACED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Runs `f` with `cuts` as the rectangles cut out of the popup (`round_popup` reads the shared list).
    fn with_cuts<T>(cuts: &[Frame], f: impl FnOnce() -> T) -> T {
        let saved = CUTS.with(|current| current.replace(cuts.to_vec()));
        let result = f();
        CUTS.with(|current| *current.borrow_mut() = saved);
        result
    }

    fn url(session: u64) -> String {
        format!("https://{HOST}/host?s={session}")
    }

    fn serve(request: &wry::http::Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
        let not_found = || Response::builder().status(404).body(Cow::Borrowed(&[][..])).unwrap_or_default();
        if request.uri().path() != "/host" {
            note(format!("unexpected request {}", request.uri()));
            return not_found();
        }
        let session = request
            .uri()
            .query()
            .and_then(|query| query.split('&').find_map(|pair| pair.strip_prefix("s=")))
            .and_then(|value| value.parse::<u64>().ok());
        let Some(html) = session.and_then(page_html) else {
            note(format!("host page requested for an unknown session ({:?})", request.uri()));
            return not_found();
        };
        note(format!("host page served for session {}", session.unwrap_or_default()));
        Response::builder()
            .header("Content-Type", "text/html; charset=utf-8")
            .header("Cache-Control", "no-store")
            .header("Referrer-Policy", "no-referrer")
            .body(Cow::Owned(html.into_bytes()))
            .unwrap_or_default()
    }

    /// RGBA of the window background, written by the UI thread and read when the view is built.
    static BACKGROUND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    /// Shows the app of `session` over `area` (window coordinates). Called while painting.
    pub(crate) fn place(window: &Window, session: u64, area: Bounds<Pixels>, visible: bool) {
        PLACED.with(|placed| placed.set(true));
        // The view paints this colour before (and under) the app, so no white frame shows while it starts.
        let base: gpui::Rgba = jubbio_ui::theme::Theme::surface_base().into();
        let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
        BACKGROUND.store(
            channel(base.r) << 24 | channel(base.g) << 16 | channel(base.b) << 8 | 0xff,
            std::sync::atomic::Ordering::Relaxed,
        );
        let rect = (
            f32::from(area.origin.x),
            f32::from(area.origin.y),
            f32::from(area.size.width),
            f32::from(area.size.height),
        );
        let cuts = crate::video::overlay_cuts(area, false);
        let unchanged = LAST.with(|last| last.borrow().as_ref().is_some_and(|(s, r, c, v)| *s == session && *r == rect && *c == cuts && *v == visible));
        if unchanged {
            return;
        }
        use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
        let RawWindowHandle::Win32(win) = handle.as_raw() else { return };
        #[cfg(debug_assertions)]
        if crate::bench::requested().is_some() && crate::video::app_host::trace_enabled() {
            let over_control = cuts.iter().any(|&(x, y, w, h)| {
                (x..x + w).contains(&(rect.2 / 2.)) && (y..y + h).contains(&(rect.3 - 50.))
            });
            let covered = cuts.contains(&(0., 0., rect.2, rect.3));
            trace(format!("viewport={rect:?} native_fullscreen={} cuts={} covered={covered} control_hit={over_control}", window.is_fullscreen(), cuts.len()));
        }
        LAST.with(|last| *last.borrow_mut() = Some((session, rect, cuts.clone(), visible)));
        let _ = crate::video::host().send(Cmd::App(AppCmd::Show { owner: win.hwnd.get(), session, rect, cuts, visible }));
    }

    /// End of a frame: a view nobody placed is hidden (another page covers the channel).
    pub(crate) fn finish_frame() {
        if !PLACED.with(|placed| placed.replace(false)) {
            park();
        }
    }

    /// Hides the view but keeps the app alive (a dialog or settings panel covers the window).
    pub(crate) fn park() {
        if LAST.with(|last| last.borrow_mut().take()).is_some() {
            let _ = crate::video::host().send(Cmd::App(AppCmd::Park));
        }
    }

    /// Destroys the view (the channel was left): the app and its bridge end.
    pub(crate) fn close() {
        LAST.with(|last| *last.borrow_mut() = None);
        if let Some(tx) = crate::video::COMMANDS.get() {
            let _ = tx.send(Cmd::App(AppCmd::Close));
        }
    }

    /// Runs a script in the host page of `session`.
    pub(crate) fn eval(session: u64, script: String) {
        let _ = crate::video::host().send(Cmd::App(AppCmd::Eval(session, script)));
    }

    /// Answers a bridge call without a result (`undefined`).
    pub(crate) fn reply_void(session: u64, id: &str) {
        let script = format!("window.__jb&&window.__jb.resolve({},true,undefined)", serde_json::to_string(id).unwrap_or_default());
        eval(session, script);
    }

    /// Answers a bridge call.
    pub(crate) fn reply(session: u64, id: &str, ok: bool, payload: &Value) {
        let script = format!(
            "window.__jb&&window.__jb.resolve({},{},{})",
            serde_json::to_string(id).unwrap_or_default(),
            ok,
            payload
        );
        eval(session, script);
    }

    #[cfg(test)]
    pub(crate) fn open_projection_test(session: u64) {
        // The test creates its own off-screen popup on the real host thread.
        for visible in [false, true] {
            let _ = crate::video::host().send(Cmd::App(AppCmd::Show {
                owner: 0, session, rect: (-16000., 0., 1600., 900.), cuts: vec![], visible,
            }));
        }
    }

    pub(crate) fn projection(session: u64, event: ProjectionEvent) {
        if let Some(tx) = crate::video::COMMANDS.get() {
            let _ = tx.send(Cmd::App(AppCmd::Projection(session, event)));
        }
    }

    pub(crate) fn run(command: AppCmd) {
        match command {
            AppCmd::Show { owner, session, rect, cuts, visible } => show(owner, session, rect, cuts, visible),
            AppCmd::Park => APP.with(|slot| {
                if let Some(app) = slot.borrow_mut().as_mut() {
                    app.visible = false;
                    let _ = app.view.set_visible(false);
                    sync_popup(app.owner, app.hwnd, false);
                }
            }),
            AppCmd::Close => close_now(),
            AppCmd::Projection(session, event) => APP.with(|slot| {
                if let Some(app) = slot.borrow_mut().as_mut().filter(|app| app.session == session) {
                    crate::voice::social::project(session, event, &app.view, &mut app.projection, app.visible);
                }
            }),
            AppCmd::Eval(session, script) => APP.with(|slot| {
                if let Some(app) = slot.borrow().as_ref().filter(|app| app.session == session) {
                    if let Err(error) = app.view.evaluate_script(&script) {
                        trace(format!("script failed: {error}"));
                    }
                }
            }),
        }
    }

    fn close_now() {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().take() {
                let popup = app.hwnd;
                drop(app);
                destroy_popup(popup);
            }
        });
    }

    fn show(owner: isize, session: u64, rect: Frame, cuts: Vec<Frame>, visible: bool) {
        if APP.with(|slot| slot.borrow().as_ref().is_some_and(|app| app.session != session)) {
            close_now();
        }
        let existing = APP.with(|slot| {
            let mut slot = slot.borrow_mut();
            let Some(app) = slot.as_mut() else { return false };
            if app.visible != visible {
                let _ = app.view.set_visible(visible);
                app.visible = visible;
                if visible && app.projection.is_some() {
                    projection(session, ProjectionEvent::Frame);
                }
            }
            if app.rect != rect || app.cuts != cuts {
                with_cuts(&cuts, || move_popup(app.owner, app.hwnd, rect, None, app.corners));
                if app.rect.2 != rect.2 || app.rect.3 != rect.3 {
                    let _ = app.view.set_bounds(bounds((0.0, 0.0, rect.2, rect.3)));
                }
                app.rect = rect;
                app.cuts = cuts.clone();
            }
            sync_popup(app.owner, app.hwnd, visible);
            true
        });
        if existing {
            return;
        }
        // A loading app must stay behind the GPUI spinner from the moment its window is created.
        let social = crate::voice::social::builder(session);
        let corners = if social.is_some() { Corners::Square } else { Corners::All };
        let popup = with_cuts(&cuts, || create_popup(owner, rect, None, corners, visible));
        let Some(popup) = popup else {
            note("the popup window could not be created");
            return;
        };
        use wry::WebViewBuilderExtWindows;
        let background = BACKGROUND.load(std::sync::atomic::Ordering::Relaxed);
        let builder = if let Some(builder) = social {
            builder.with_visible(visible).with_https_scheme(true)
                .with_bounds(bounds((0.0, 0.0, rect.2, rect.3)))
        } else {
            WebViewBuilder::new()
            .with_visible(visible)
            .with_background_color(((background >> 24) as u8, (background >> 16) as u8, (background >> 8) as u8, 255))
            .with_https_scheme(true)
            // third-party content never inherits the microphone, camera or notification grants of the players
            .with_permission_handler(|_| wry::PermissionResponse::Deny)
            .with_custom_protocol("jubbioapp".into(), |_id, request| serve(&request))
            .with_bounds(bounds((0.0, 0.0, rect.2, rect.3)))
            // only the host page may navigate the view, and nothing opens a window
            .with_navigation_handler(|target| {
                let allowed = target.starts_with(&format!("https://{HOST}/")) || target == "about:blank";
                if !allowed {
                    note(format!("blocked navigation to {target}"));
                }
                allowed
            })
            .with_new_window_req_handler(|target, _| {
                note(format!("blocked window for {target}"));
                wry::NewWindowResponse::Deny
            })
            .with_ipc_handler(move |request: wry::http::Request<String>| {
                // a call counts only when the host page sent it, never the app's own frame
                let from_host = request.uri().host() == Some(HOST) && request.uri().path() == "/host";
                if !from_host {
                    note(format!("ignored a call from {}", request.uri()));
                    return;
                }
                accept(session, request.body());
            })
            .with_url(&url(session))
        };
        let built = builder.build_as_child(&Hwnd(popup));
        match built {
            Ok(view) => APP.with(|slot| {
                note(format!("view built for session {session} ({:.0}x{:.0}, visible: {visible})", rect.2, rect.3));
                *slot.borrow_mut() =
                    Some(AppView { session, projection: None, view, hwnd: popup, owner, rect, cuts, corners, visible });
            }),
            Err(error) => {
                destroy_popup(popup);
                note(format!("the view could not be built: {error}"));
            }
        }
    }

    /// The popup follows a moving or minimised window.
    pub(crate) fn follow_owner() {
        APP.with(|slot| {
            if let Some(app) = slot.borrow().as_ref() {
                with_cuts(&app.cuts, || move_popup(app.owner, app.hwnd, app.rect, None, app.corners));
                sync_popup(app.owner, app.hwnd, app.visible);
            }
        });
    }
}

// ---------------------------------------------------------------------------
// macOS and Linux (X11): the same host page in a WebView over the app area. macOS embeds it in the GPUI NSView like the
// video player; Linux lays an undecorated GTK window over it on the GTK thread of the video player (`video_linux.rs`).
// Neither can cut a menu out of a view: while a menu or popover covers the app, the view is hidden. Wayland has no
// foreign window to lay over the app, so the channel keeps its placeholder there.
// ---------------------------------------------------------------------------

#[cfg(not(windows))]
pub(crate) use other::{close, eval, finish_frame, park, place, reply, reply_void};
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) use other::AppCmd;

#[cfg(not(windows))]
mod other {
    use super::{accept, frame_may_load, note, page_html, trace};
    use crate::video::{bounds, Frame};
    use gpui::{Bounds, Pixels, Window};
    use serde_json::Value;
    use std::borrow::Cow;
    use std::cell::{Cell, RefCell};
    use wry::http::Response;
    use wry::WebViewBuilder;

    pub(super) const HOST: &str = "jubbioapp.localhost";

    #[cfg(all(unix, not(target_os = "macos")))]
    pub(crate) enum AppCmd {
        Show { origin: (f32, f32), session: u64, rect: Frame, cuts: Vec<Frame>, visible: bool },
        Park,
        Close,
        Eval(u64, String),
    }

    thread_local! {
        static LAST: RefCell<Option<(u64, Frame, Vec<Frame>, bool)>> = const { RefCell::new(None) };
        /// `place` ran in this frame: a frame without it hides the view (the channel page is not painted).
        static PLACED: Cell<bool> = const { Cell::new(false) };
    }

    /// RGBA of the window background, written by the UI thread and read when the view is built.
    static BACKGROUND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    pub(super) fn url(session: u64) -> String {
        format!("jubbioapp://{HOST}/host?s={session}")
    }

    fn serve(request: &wry::http::Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
        let not_found = || Response::builder().status(404).body(Cow::Borrowed(&[][..])).unwrap_or_default();
        if request.uri().path() != "/host" {
            note(format!("unexpected request {}", request.uri()));
            return not_found();
        }
        let session = request
            .uri()
            .query()
            .and_then(|query| query.split('&').find_map(|pair| pair.strip_prefix("s=")))
            .and_then(|value| value.parse::<u64>().ok());
        let Some(html) = session.and_then(page_html) else {
            note(format!("host page requested for an unknown session ({:?})", request.uri()));
            return not_found();
        };
        Response::builder()
            .header("Content-Type", "text/html; charset=utf-8")
            .header("Cache-Control", "no-store")
            .header("Referrer-Policy", "no-referrer")
            .body(Cow::Owned(html.into_bytes()))
            .unwrap_or_default()
    }

    /// The view of `session`, configured like the Windows one: only the host page may call the client, and the apps
    /// inside it get no device permission.
    pub(super) fn builder<'a>(session: u64, rect: Frame) -> WebViewBuilder<'a> {
        if let Some(builder) = crate::voice::social::builder(session) {
            return builder.with_bounds(bounds((0.0, 0.0, rect.2, rect.3)));
        }
        let background = BACKGROUND.load(std::sync::atomic::Ordering::Relaxed);
        WebViewBuilder::new()
            .with_background_color(((background >> 24) as u8, (background >> 16) as u8, (background >> 8) as u8, 255))
            .with_permission_handler(|_| wry::PermissionResponse::Deny)
            .with_custom_protocol("jubbioapp".into(), |_id, request| serve(&request))
            .with_bounds(bounds((0.0, 0.0, rect.2, rect.3)))
            .with_navigation_handler(|target| {
                let allowed = target.starts_with(&format!("jubbioapp://{HOST}/")) || frame_may_load(&target);
                if !allowed {
                    note(format!("blocked navigation to {target}"));
                }
                allowed
            })
            .with_new_window_req_handler(|target, _| {
                note(format!("blocked window for {target}"));
                wry::NewWindowResponse::Deny
            })
            .with_ipc_handler(move |request: wry::http::Request<String>| {
                let from_host = request.uri().host() == Some(HOST) && request.uri().path() == "/host";
                if !from_host {
                    note(format!("ignored a call from {}", request.uri()));
                    return;
                }
                accept(session, request.body());
            })
            .with_url(&url(session))
    }

    /// Shows the app of `session` over `area` (window coordinates). Called while painting.
    pub(crate) fn place(window: &Window, session: u64, area: Bounds<Pixels>, visible: bool) {
        PLACED.with(|placed| placed.set(true));
        let base: gpui::Rgba = jubbio_ui::theme::Theme::surface_base().into();
        let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
        BACKGROUND.store(
            channel(base.r) << 24 | channel(base.g) << 16 | channel(base.b) << 8 | 0xff,
            std::sync::atomic::Ordering::Relaxed,
        );
        let rect = (
            f32::from(area.origin.x),
            f32::from(area.origin.y),
            f32::from(area.size.width),
            f32::from(area.size.height),
        );
        let cuts = crate::video::overlay_cuts(area, false);
        if LAST.with(|last| last.borrow().as_ref().is_some_and(|(s, r, c, v)| *s == session && *r == rect && *c == cuts && *v == visible)) {
            return;
        }
        use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
        #[cfg(target_os = "macos")]
        {
            let RawWindowHandle::AppKit(app) = handle.as_raw() else { return };
            LAST.with(|last| *last.borrow_mut() = Some((session, rect, cuts.clone(), visible)));
            super::mac::show(app.ns_view.as_ptr() as isize, session, rect, &cuts, visible);
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if matches!(handle.as_raw(), RawWindowHandle::Wayland(_)) {
                return;
            }
            let origin = window.bounds().origin;
            LAST.with(|last| *last.borrow_mut() = Some((session, rect, cuts.clone(), visible)));
            crate::video::linux::send_app(AppCmd::Show { origin: (f32::from(origin.x), f32::from(origin.y)), session, rect, cuts, visible });
        }
    }

    /// End of a frame: a view nobody placed is hidden (another page covers the channel).
    pub(crate) fn finish_frame() {
        if !PLACED.with(|placed| placed.replace(false)) {
            park();
        }
    }

    /// Hides the view but keeps the app alive (a dialog or settings panel covers the window).
    pub(crate) fn park() {
        if LAST.with(|last| last.borrow_mut().take()).is_some() {
            #[cfg(target_os = "macos")]
            super::mac::park();
            #[cfg(all(unix, not(target_os = "macos")))]
            crate::video::linux::send_app(AppCmd::Park);
        }
    }

    /// Destroys the view (the channel was left): the app and its bridge end.
    pub(crate) fn close() {
        LAST.with(|last| *last.borrow_mut() = None);
        #[cfg(target_os = "macos")]
        super::mac::close();
        #[cfg(all(unix, not(target_os = "macos")))]
        crate::video::linux::close_app();
    }

    /// Runs a script in the host page of `session`.
    pub(crate) fn eval(session: u64, script: String) {
        #[cfg(target_os = "macos")]
        super::mac::eval(session, &script);
        #[cfg(all(unix, not(target_os = "macos")))]
        crate::video::linux::send_app(AppCmd::Eval(session, script));
        #[cfg(not(any(target_os = "macos", all(unix, not(target_os = "macos")))))]
        let _ = (session, script);
    }

    /// Answers a bridge call without a result (`undefined`).
    pub(crate) fn reply_void(session: u64, id: &str) {
        let script = format!("window.__jb&&window.__jb.resolve({},true,undefined)", serde_json::to_string(id).unwrap_or_default());
        eval(session, script);
    }

    /// Answers a bridge call.
    pub(crate) fn reply(session: u64, id: &str, ok: bool, payload: &Value) {
        let script = format!("window.__jb&&window.__jb.resolve({},{},{})", serde_json::to_string(id).unwrap_or_default(), ok, payload);
        eval(session, script);
    }

    #[allow(dead_code)]
    pub(super) fn log(text: String) {
        trace(text);
    }
}

#[cfg(target_os = "macos")]
pub(crate) use mac::pointer::set_room_pointer;

#[cfg(target_os = "macos")]
mod mac {
    pub(super) mod pointer;
    use super::other::builder;
    use super::{note, trace};
    use crate::video::{macos::{child_bounds, Surface}, Frame};
    use std::cell::RefCell;
    use wry::{WebView, WebViewExtMacOS};

    struct AppView {
        session: u64,
        pointer: Option<pointer::Capture>,
        surface: Surface,
        view: WebView,
        rect: Frame,
        visible: bool,
    }

    thread_local! {
        static APP: RefCell<Option<AppView>> = const { RefCell::new(None) };
    }

    pub(super) fn show(parent: isize, session: u64, rect: Frame, cuts: &[Frame], visible: bool) {
        if APP.with(|slot| slot.borrow().as_ref().is_some_and(|app| app.session != session)) {
            close();
        }
        let existing = APP.with(|slot| {
            let mut slot = slot.borrow_mut();
            let Some(app) = slot.as_mut() else { return false };
            if visible {
                app.surface.layout(rect, None, cuts);
                if app.pointer.is_some() && app.view.webview().isHiddenOrHasHiddenAncestor() {
                    app.release_pointer();
                }
            } else {
                app.release_pointer();
                app.surface.set_hidden(true);
            }
            if app.rect != rect {
                let _ = app.view.set_bounds(child_bounds(rect));
                app.rect = rect;
            }
            if app.visible != visible {
                let _ = app.view.set_visible(visible);
                app.visible = visible;
            }
            true
        });
        if existing {
            return;
        }
        let surface = Surface::new(parent);
        if visible {
            surface.layout(rect, None, cuts);
        } else {
            surface.set_hidden(true);
        }
        match builder(session, rect).build_as_child(&surface.parent()) {
            Ok(view) => {
                note(format!("view built for session {session} ({:.0}x{:.0}, visible: {visible})", rect.2, rect.3));
                if !visible {
                    let _ = view.set_visible(false);
                }
                APP.with(|slot| *slot.borrow_mut() = Some(AppView { session, pointer: None, surface, view, rect, visible }));
            }
            Err(error) => note(format!("the view could not be built: {error}")),
        }
    }

    pub(super) fn park() {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().as_mut() {
                app.visible = false;
                app.release_pointer();
                app.surface.set_hidden(true);
                let _ = app.view.set_visible(false);
            }
        });
    }

    pub(super) fn close() {
        APP.with(|slot| *slot.borrow_mut() = None);
    }

    pub(super) fn eval(session: u64, script: &str) {
        APP.with(|slot| {
            if let Some(app) = slot.borrow().as_ref().filter(|app| app.session == session) {
                if let Err(error) = app.view.evaluate_script(script) {
                    trace(format!("script failed: {error}"));
                }
            }
        });
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) mod linux {
    use super::other::builder;
    use super::{note, trace, AppCmd};
    use crate::video::{linux::{host_window, position, shape}, Frame};
    use gtk::prelude::*;
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, Ordering};
    use wry::{WebView, WebViewBuilderExtUnix};

    static ACTIVE: AtomicBool = AtomicBool::new(false);

    pub(crate) fn active() -> bool {
        ACTIVE.load(Ordering::Relaxed)
    }

    struct AppView {
        session: u64,
        view: WebView,
        window: gtk::Window,
        rect: Frame,
        origin: (f32, f32),
        cuts: Vec<Frame>,
        visible: bool,
    }

    thread_local! {
        static APP: RefCell<Option<AppView>> = const { RefCell::new(None) };
    }

    /// Runs on the GTK thread of the video player.
    pub(crate) fn run(command: AppCmd) {
        match command {
            AppCmd::Show { origin, session, rect, cuts, visible } => show(origin, session, rect, cuts, visible),
            AppCmd::Park => APP.with(|slot| {
                if let Some(app) = slot.borrow_mut().as_mut() {
                    app.visible = false;
                    ACTIVE.store(false, Ordering::Relaxed);
                    app.window.hide();
                }
            }),
            AppCmd::Close => close(),
            AppCmd::Eval(session, script) => APP.with(|slot| {
                if let Some(app) = slot.borrow().as_ref().filter(|app| app.session == session) {
                    if let Err(error) = app.view.evaluate_script(&script) {
                        trace(format!("script failed: {error}"));
                    }
                }
            }),
        }
    }

    pub(crate) fn close() {
        APP.with(|slot| {
            if let Some(app) = slot.borrow_mut().take() {
                ACTIVE.store(false, Ordering::Relaxed);
                app.window.close();
            }
        });
    }

    fn layout(app: &AppView) {
        if app.visible {
            app.window.show_all();
            position(&app.window, app.origin, app.rect);
            shape(&app.window, app.rect, app.rect, &app.cuts);
        } else {
            ACTIVE.store(false, Ordering::Relaxed);
            app.window.hide();
        }
    }

    fn show(origin: (f32, f32), session: u64, rect: Frame, cuts: Vec<Frame>, visible: bool) {
        if APP.with(|slot| slot.borrow().as_ref().is_some_and(|app| app.session != session)) {
            close();
        }
        let existing = APP.with(|slot| {
            let mut slot = slot.borrow_mut();
            let Some(app) = slot.as_mut() else { return false };
            app.rect = rect;
            app.origin = origin;
            app.visible = visible;
            app.cuts = cuts.clone();
            layout(app);
            true
        });
        if existing {
            return;
        }
        let (window, container) = host_window(true);
        window.connect_is_active_notify(|window| {
            ACTIVE.store(window.is_active() && window.is_visible(), Ordering::Relaxed);
        });
        match builder(session, rect).build_gtk(&container) {
            Ok(view) => {
                note(format!("view built for session {session} ({:.0}x{:.0}, visible: {visible})", rect.2, rect.3));
                let app = AppView { session, view, window, rect, origin, cuts, visible };
                layout(&app);
                APP.with(|slot| *slot.borrow_mut() = Some(app));
            }
            Err(error) => {
                window.close();
                note(format!("the view could not be built: {error}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_secrets() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
    }

    #[test]
    fn the_app_frame_may_load_its_address() {
        assert!(frame_may_load("https://app.example.com/index.html"));
        assert!(frame_may_load("about:blank"));
        assert!(!frame_may_load("file:///etc/passwd"));
        assert!(!frame_may_load("jubbio://invite/x"));
    }

    #[test]
    fn validates_calls() {
        let call = |body: &str| parse_call(1, "s3", body);
        assert!(matches!(call(r#"{"k":"s3","t":"rpc","id":"r12","method":"rooms.list","params":{}}"#), Ok(Some(Event::Rpc { .. }))));
        assert!(call(r#"{"t":"loaded"}"#).is_err());
        assert!(call(r#"{"k":"x","t":"loaded"}"#).is_err());
        assert!(matches!(call(r#"{"k":"s3","t":"loaded"}"#), Ok(Some(Event::Loaded(1)))));
        assert!(call(r#"{"k":"s3","t":"rpc","id":"x1","method":"rooms.list","params":{}}"#).is_err());
        assert!(call(r#"{"k":"s3","t":"rpc","id":"r1","method":"nope","params":{}}"#).is_err());
        assert!(call(r#"{"k":"s3","t":"rpc","id":"r1","method":"rooms.list","params":[]}"#).is_err());
        assert!(call(r#"{"k":"s3","t":"abort","id":"r1234567890123456789012345"}"#).is_err());
        assert!(call(r#"{"k":"s3","t":"zzz"}"#).is_err());
    }
}
