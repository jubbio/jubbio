//! Inline video (the Slint client's `webview.rs` + `video.rs`): GPUI has no video decoder, so the
//! gallery lays a platform WebView over the black video area. It loads the same player page the
//! Slint client uses (`tools/video-player-preview.html`), served by a custom protocol so the page
//! and the Inter font come from the app and only the video itself from the network.
//! Windows hosts it in an owned popup window, macOS embeds it in the GPUI NSView, Linux in a GTK
//! window (see `video_macos.rs` / `video_linux.rs`).
use gpui::{Bounds, Pixels, Window};
use std::borrow::Cow;
use std::cell::RefCell;
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::http::Response;
use wry::Rect;
#[cfg(windows)]
use wry::{WebView, WebViewBuilder};
pub(crate) mod app_host;
pub(crate) mod audio;
pub(crate) mod sticker_preview;
pub(crate) mod stream_scroll;
#[cfg(target_os = "macos")]
#[path = "video_macos.rs"]
mod macos;
#[cfg(all(unix, not(target_os = "macos")))]
#[path = "video_linux.rs"]
mod linux;

const HOST: &str = crate::stream_embed::HOST;
static INTER_FONT: &[u8] = include_bytes!("../assets/fonts/inter/Inter-Variable.ttf");

#[cfg(windows)]
struct Player {
    view: WebView,
    chat: Option<Chat>,
    source: String,
    rect: (f32, f32, f32, f32),
    visible: bool,
    /// A new source was set and its page has not finished loading: the popup stays hidden, so the previous
    /// page (an audio pill, say) is never shown at the new source's position.
    loading: bool,
    loading_since: Option<std::time::Instant>,
    /// The overlay cut-outs the window region was last built with.
    cuts: Vec<Frame>,
    /// Pre-fullscreen geometry; restored when the player leaves fullscreen.
    base_rect: (f32, f32, f32, f32),
    /// True while the HTML player asked for fullscreen via `window.ipc.postMessage('fs:on')`.
    fullscreen: bool,
    /// The popup window the view lives in (the fullscreen handler resizes it).
    hwnd: isize,
    /// The GPUI window the popup is owned by and laid over.
    owner: isize,
}

#[cfg(windows)]
thread_local! {
    static PLAYER: RefCell<Option<Player>> = const { RefCell::new(None) };
    static CLIP: RefCell<Option<(f32,f32,f32,f32)>> = const { RefCell::new(None) };
    /// Rectangles (relative to the player) of menus / popovers drawn over it: cut out of its window.
    static CUTS: RefCell<Vec<(f32,f32,f32,f32)>> = const { RefCell::new(Vec::new()) };
    static CUTS_APPLIED: RefCell<std::collections::HashMap<isize, Vec<(f32,f32,f32,f32)>>> = RefCell::new(std::collections::HashMap::new());
}

type Frame = (f32, f32, f32, f32);
#[cfg(windows)]
#[derive(Clone, Copy, PartialEq)]
enum Corners {
    All,
    Square,
    Top,
    Panel(u8),
    /// Fully rounded ends (the audio pill).
    Pill,
}
#[cfg(windows)]
fn player_corners(source: &str) -> Corners {
    if crate::stream_embed::StreamEmbed::is_source(source) {
        Corners::Top
    } else if source.starts_with("chat-audio:") {
        Corners::Pill
    } else {
        Corners::All
    }
}
#[cfg(windows)]
struct Chat {
    view: WebView,
    url: String,
    hwnd: isize,
    rect: Frame,
    clip: Frame,
    corners: Corners,
}
#[cfg(windows)]
thread_local! {
    static CHAT_PLACEMENT: RefCell<Option<(Frame,Frame)>> = const { RefCell::new(None) };
    static NATIVE_CHAT_CUTS: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) };
}
thread_local! {
    static LAST_CHAT: RefCell<Option<(Frame,Frame)>> = const { RefCell::new(None) };
}
#[cfg(windows)]
fn drop_chat(player: &mut Player) {
    if let Some(chat) = player.chat.take() {
        let Chat { view, hwnd, .. } = chat;
        drop(view);
        destroy_popup(hwnd);
    }
}
#[cfg(windows)]
fn layout_views(player: &mut Player, rect: Frame) {
    let _ = player.view.set_bounds(bounds((0.0, 0.0, rect.2, rect.3)));
    if let Some(chat) = &player.chat {
        sync_popup(player.owner, chat.hwnd, !player.fullscreen);
    }
}
#[cfg(windows)]
fn sync_chat(player: &mut Player) {
    if player.fullscreen {
        if let Some(chat) = &player.chat {
            sync_popup(player.owner, chat.hwnd, false);
        }
        return;
    }
    let source = crate::stream_embed::StreamEmbed::parse(&player.source)
        .and_then(|embed| Some((embed.chat_url()?, Corners::Panel(embed.chat_corner_radius()))));
    let placement = CHAT_PLACEMENT.with(|at| *at.borrow());
    let Some(((url, corners), (rect, clip))) = source.zip(placement) else {
        drop_chat(player);
        return;
    };
    if let Some(chat) = player.chat.as_mut() {
        if chat.url != url {
            let _ = chat.view.load_url(&url);
            chat.url = url;
        }
        move_popup(player.owner, chat.hwnd, rect, Some(clip), corners);
        if chat.rect != rect {
            let _ = chat.view.set_bounds(bounds((0.0, 0.0, rect.2, rect.3)));
        }
        chat.rect = rect;
        chat.clip = clip;
        chat.corners = corners;
        sync_popup(player.owner, chat.hwnd, true);
        return;
    }
    let Some(hwnd) = create_popup(player.owner, rect, Some(clip), corners, true) else {
        return;
    };
    match WebViewBuilder::new()
        .with_permission_handler(crate::os::permissions::webview)
        .with_bounds(bounds((0.0, 0.0, rect.2, rect.3)))
        .with_url(&url)
        .build_as_child(&Hwnd(hwnd))
    {
        Ok(view) => {
            player.chat = Some(Chat {
                view,
                url,
                hwnd,
                rect,
                clip,
                corners,
            })
        }
        Err(error) => {
            destroy_popup(hwnd);
            eprintln!("stream chat: {error}");
        }
    }
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => match u8::from_str_radix(&text[i + 1..i + 3], 16) {
                Ok(value) => {
                    out.push(value);
                    i += 3;
                }
                Err(_) => {
                    out.push(b'%');
                    i += 1;
                }
            },
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn player_html(src: &str) -> String {
    const TEMPLATE: &str = include_str!("../tools/video-player.html");
    let safe = src
        .replace('\\', "\\\\")
        .replace('\'', "\\'")
        .replace('"', "\\\"")
        .replace('<', "\\x3c")
        .replace(['\n', '\r'], "");
    // the page holds the source in a single-quoted string: `'__VIDEO_SRC__'` (minified quotes may differ)
    TEMPLATE.replace("__VIDEO_SRC__", &safe)
}

/// Files the preview may play (a local file never leaves the machine; ids index this list).
static LOCAL_FILES: std::sync::Mutex<Vec<std::path::PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Player source for a local video (the composer's attachment preview): `local-video:local/<id>`.
/// Its own prefix keeps the chat rows' unpainted-frame hide (`finish_chat_media_frame`) away from it: the preview
/// is painted in a deferred layer, after those rows.
pub(crate) fn local_video_source(path: &std::path::Path) -> String {
    let mut files = LOCAL_FILES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let id = match files.iter().position(|known| known == path) {
        Some(id) => id,
        None => {
            files.push(path.to_owned());
            files.len() - 1
        }
    };
    format!("local-video:local/{id}")
}

/// Serves a registered local file with byte ranges (the media element seeks with them).
fn serve_local(request: &wry::http::Request<Vec<u8>>, id: &str) -> Response<Cow<'static, [u8]>> {
    use std::io::{Read, Seek, SeekFrom};
    const CHUNK: u64 = 8 * 1024 * 1024;
    let not_found = || Response::builder().status(404).body(Cow::Borrowed(&[][..])).unwrap_or_default();
    let Some(path) = id.parse::<usize>().ok().and_then(|id| {
        LOCAL_FILES.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(id).cloned()
    }) else { return not_found() };
    let Ok(mut file) = std::fs::File::open(&path) else { return not_found() };
    let Ok(length) = file.metadata().map(|meta| meta.len()) else { return not_found() };
    if length == 0 { return not_found() }
    let (start, end) = request
        .headers()
        .get("range")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("bytes="))
        .and_then(|value| value.split_once('-'))
        .map(|(from, to)| {
            let start = from.parse::<u64>().unwrap_or(0).min(length - 1);
            let end = to.parse::<u64>().unwrap_or(length - 1).min(length - 1).max(start);
            (start, end.min(start + CHUNK - 1))
        })
        .unwrap_or((0, (length - 1).min(CHUNK - 1)));
    let mut bytes = vec![0u8; (end - start + 1) as usize];
    if file.seek(SeekFrom::Start(start)).is_err() || file.read_exact(&mut bytes).is_err() { return not_found() }
    let mime = match path.extension().and_then(|ext| ext.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "webm" => "video/webm",
        "wav" => "audio/wav",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        _ => "video/mp4",
    };
    Response::builder()
        .status(206)
        .header("Content-Type", mime)
        .header("Accept-Ranges", "bytes")
        .header("Content-Range", format!("bytes {start}-{end}/{length}"))
        .body(Cow::Owned(bytes))
        .unwrap_or_default()
}

fn page(request: &wry::http::Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let path = request.uri().path().trim_start_matches('/');
    if let Some(key) = path.strip_prefix("watch-state/").and_then(|key| key.parse::<u64>().ok()) {
        return Response::builder().header("Content-Type", "application/json")
            .header("Cache-Control", "no-store")
            .body(Cow::Owned(crate::voice::watch_together::player_state(key, request.body()).to_string().into_bytes()))
            .unwrap_or_default();
    }
    if let Some(key) = path.strip_prefix("sticker-preview/").and_then(|id| id.parse().ok()) {
        return sticker_preview::serve(key, request);
    }
    if let Some(id) = path.strip_prefix("local/") {
        return serve_local(request, id);
    }
    if path == "font/inter" {
        return Response::builder()
            .header("Content-Type", "font/ttf")
            .header("Cache-Control", "public, max-age=31536000")
            .body(Cow::Borrowed(INTER_FONT))
            .unwrap_or_default();
    }
    let source = request
        .uri()
        .query()
        .and_then(|query| query.split('&').find_map(|pair| pair.strip_prefix("u=")))
        .map(decode)
        .unwrap_or_default();
    if let Some(key) = source.strip_prefix("sticker-video:").and_then(|id| id.parse().ok()) {
        return sticker_preview::html(key);
    }
    if let Some(key) = source.strip_prefix("chat-watch:").and_then(|key| key.parse::<u64>().ok()) {
        let html = include_str!("../tools/watch-together.html").replace("__WATCH_KEY__", &key.to_string());
        return Response::builder().header("Content-Type", "text/html; charset=utf-8")
            .header("Cache-Control", "no-store").body(Cow::Owned(html.into_bytes())).unwrap_or_default();
    }
    if let Some(html) = source.strip_prefix("audio-engine:").and_then(audio::html) {
        return Response::builder().header("Content-Type", "text/html; charset=utf-8")
            .header("Cache-Control", "no-store").body(Cow::Owned(html.into_bytes())).unwrap_or_default();
    }
    if let Some(url) = source.strip_prefix("chat-audio:").filter(|url| url.starts_with("https://")) {
        return Response::builder().header("Content-Type", "text/html; charset=utf-8")
            .body(Cow::Owned(crate::audio_player::html(url).into_bytes())).unwrap_or_default();
    }
    if let Some(url) = source.strip_prefix("chat-changelog:") {
        let url = url.replace('&', "&amp;").replace('"', "&quot;")
            .replace('<', "&lt;").replace('>', "&gt;");
        let html = format!(
            r#"<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; media-src https:; style-src 'unsafe-inline'"><style>body{{margin:0;background:#000}}video{{display:block;width:100vw;height:100vh;object-fit:cover}}</style><video src="{url}" autoplay loop muted playsinline disablepictureinpicture></video>"#
        );
        return Response::builder().header("Content-Type", "text/html; charset=utf-8")
            .body(Cow::Owned(html.into_bytes())).unwrap_or_default();
    }
    if let Some(stream) = crate::stream_embed::StreamEmbed::parse(&source) {
        return Response::builder()
            .header("Content-Type", "text/html; charset=utf-8")
            .body(Cow::Owned(stream.html().into_bytes()))
            .unwrap_or_default();
    }
    // only the media itself comes from outside
    let source = source.strip_prefix("chat-video:").or_else(|| source.strip_prefix("local-video:")).unwrap_or(&source);
    let local;
    let source = if source.starts_with("https://") {
        source
    } else if source.starts_with("local/") {
        #[cfg(windows)]
        { local = format!("https://{HOST}/{source}"); }
        #[cfg(not(windows))]
        { local = format!("embed://{HOST}/{source}"); }
        local.as_str()
    } else {
        ""
    };
    Response::builder()
        .header("Content-Type", "text/html; charset=utf-8")
        .body(Cow::Owned(player_html(source).into_bytes()))
        .unwrap_or_default()
}

fn bounds(rect: (f32, f32, f32, f32)) -> Rect {
    Rect {
        position: LogicalPosition::new(f64::from(rect.0), f64::from(rect.1)).into(),
        size: LogicalSize::new(f64::from(rect.2.max(1.0)), f64::from(rect.3.max(1.0))).into(),
    }
}

/// The window as a handle the view can be parented to.
#[cfg(windows)]
struct Hwnd(isize);

#[cfg(windows)]
impl wry::raw_window_handle::HasWindowHandle for Hwnd {
    fn window_handle(&self) -> Result<wry::raw_window_handle::WindowHandle<'_>, wry::raw_window_handle::HandleError> {
        use wry::raw_window_handle::{RawWindowHandle, Win32WindowHandle, WindowHandle};
        let hwnd = std::num::NonZeroIsize::new(self.0).ok_or(wry::raw_window_handle::HandleError::Unavailable)?;
        // the window outlives the view: the view is dropped when the gallery closes
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(hwnd))) })
    }
}

thread_local! {
    static LAST: RefCell<Option<(String, (f32, f32, f32, f32))>> = const { RefCell::new(None) };
}
// Screen origin (Linux) or viewport size (macOS) the last `Show` used, so a moved or resized
// GPUI window repositions the platform host even when the video itself did not change.
#[cfg(not(windows))]
thread_local! {
    static LAST_HOST: RefCell<Option<(f32, f32, f32, f32)>> = const { RefCell::new(None) };
}

fn player_url(source: &str) -> String {
    // Custom schemes are registered as `embed://` outside WebView2; WebView2 keeps `https://`
    // because wry's `with_https_scheme(true)` is Windows-only.
    #[cfg(windows)]
    {
        format!("https://{HOST}/2?u={}", encode(source))
    }
    #[cfg(not(windows))]
    {
        format!("embed://{HOST}/2?u={}", encode(source))
    }
}

pub(crate) fn supports_native_stream_chat(window: &Window) -> bool {
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    HasWindowHandle::window_handle(window).is_ok_and(|handle| {
        matches!(handle.as_raw(), RawWindowHandle::Win32(_) | RawWindowHandle::AppKit(_) | RawWindowHandle::Xcb(_) | RawWindowHandle::Xlib(_))
    })
}

/// Uses the existing native player host; chat is a separate top-level WebView, like Electron's
/// platform-chat webview, so a platform's anti-iframe policy does not block its chat.
pub fn place_stream(
    window: &Window,
    cx: &mut gpui::App,
    source: &str,
    area: Bounds<Pixels>,
    clip: Bounds<Pixels>,
    chat: Option<Bounds<Pixels>>,
) {
    let Some((region, chat)) = stream_viewports(area, clip, chat) else {
        hide_stream();
        return;
    };
    let changed = LAST_CLIP.with(|last| {
        let changed = *last.borrow() != Some(region);
        *last.borrow_mut() = Some(region);
        changed
    });
    let chat_changed = LAST_CHAT.with(|last| {
        let changed = *last.borrow() != chat;
        *last.borrow_mut() = chat;
        changed
    });
    if changed || chat_changed {
        LAST.with(|last| *last.borrow_mut() = None);
    }
    place(window, cx, source, area);
}

fn stream_viewports(
    area: Bounds<Pixels>,
    clip: Bounds<Pixels>,
    chat: Option<Bounds<Pixels>>,
) -> Option<(Frame, Option<(Frame, Frame)>)> {
    let visible = area.intersect(&clip);
    let chat = chat.filter(|bounds| bounds.intersects(&clip)).map(|bounds| {
        let visible = bounds.intersect(&clip);
        (
            (
                f32::from(bounds.left()),
                f32::from(bounds.top()),
                f32::from(bounds.size.width),
                f32::from(bounds.size.height),
            ),
            (
                f32::from(visible.left() - bounds.left()),
                f32::from(visible.top() - bounds.top()),
                f32::from(visible.size.width),
                f32::from(visible.size.height),
            ),
        )
    });
    if (visible.size.width <= gpui::px(0.0) || visible.size.height <= gpui::px(0.0)) && chat.is_none() {
        return None;
    }
    let region = (
        f32::from(visible.left() - area.left()),
        f32::from(visible.top() - area.top()),
        f32::from(visible.size.width).max(0.0),
        f32::from(visible.size.height).max(0.0),
    );
    Some((region, chat))
}

#[cfg(test)]
#[test]
fn platform_chat_stays_visible_when_the_offline_player_is_clipped_out() {
    let area = Bounds::new(gpui::point(gpui::px(0.0), gpui::px(44.0)), gpui::size(gpui::px(600.0), gpui::px(350.0)));
    let chat = Bounds::new(gpui::point(gpui::px(608.0), gpui::px(60.0)), gpui::size(gpui::px(400.0), gpui::px(326.0)));
    let (player_clip, platform_chat) = stream_viewports(area, chat, Some(chat)).unwrap();
    assert_eq!(player_clip.2, 0.0);
    assert_eq!(platform_chat, Some(((608.0, 60.0, 400.0, 326.0), (0.0, 0.0, 400.0, 326.0))));
    assert!(stream_viewports(area, chat, None).is_none());
    assert_eq!(stream_viewports(area, area, None).unwrap().1, None);
}

pub fn hide_stream() {
    if LAST.with(|last| {
        last.borrow()
            .as_ref()
            .is_some_and(|(source, _)| crate::stream_embed::StreamEmbed::is_source(source))
    }) {
        hide();
    }
}

thread_local! {
    static CHAT_MEDIA_PAINTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static WATCH_MEDIA_PAINTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static WATCH_PLACEMENT: RefCell<Option<(String, Frame, Frame, Frame, Vec<Frame>)>> = const { RefCell::new(None) };
    static WATCH_OVERLAY: std::cell::Cell<Option<Bounds<Pixels>>> = const { std::cell::Cell::new(None) };
}

pub(crate) fn begin_watch_media_frame() {
    WATCH_OVERLAY.with(|overlay| overlay.set(None));
}

/// The primary media host must leave room for the floating card and its controls.
pub(crate) fn watch_media_overlay() -> impl gpui::IntoElement {
    use gpui::prelude::*;
    gpui::canvas(|bounds, _, _| WATCH_OVERLAY.with(|overlay| overlay.set(Some(bounds))),
        |_, _, _, _| {}).absolute().inset_0()
}

pub(crate) fn place_watch_media(window: &Window, _cx: &mut gpui::App, source: &str, area: Bounds<Pixels>) {
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let visible = area.intersect(&window.content_mask().bounds);
    if visible.size.width <= gpui::px(0.0) || visible.size.height <= gpui::px(0.0) {
        return;
    }
    let rect = (f32::from(area.left()), f32::from(area.top()),
                f32::from(area.size.width), f32::from(area.size.height));
    let clip = (f32::from(visible.left() - area.left()), f32::from(visible.top() - area.top()),
                f32::from(visible.size.width), f32::from(visible.size.height));
    let viewport = window.viewport_size();
    let origin = window.bounds().origin;
    let geometry = (f32::from(origin.x), f32::from(origin.y),
                    f32::from(viewport.width), f32::from(viewport.height));
    let cuts = overlay_cuts(area, false);
    let layout = (source.to_owned(), rect, geometry, clip, cuts);
    WATCH_MEDIA_PAINTED.with(|painted| painted.set(true));
    let changed = WATCH_PLACEMENT.with(|last| {
        let mut last = last.borrow_mut();
        if last.as_ref() == Some(&layout) {
            return false;
        }
        *last = Some(layout.clone());
        true
    });
    if !changed { return; }
    #[cfg(windows)]
    if let RawWindowHandle::Win32(win) = handle.as_raw() {
        let _ = watch_host().send(Cmd::Show(win.hwnd.get(), layout.0, rect, Some(clip), None, layout.4, Vec::new()));
    }
    #[cfg(target_os = "macos")]
    if let RawWindowHandle::AppKit(app) = handle.as_raw() {
        macos::place_watch(app.ns_view.as_ptr() as isize, source, rect, Some(clip), (geometry.2, geometry.3), layout.4);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if !matches!(handle.as_raw(), RawWindowHandle::Wayland(_)) {
        linux::place_watch(source, rect, (geometry.0, geometry.1), Some(clip), layout.4);
    }
}

fn finish_watch_media_frame() {
    if !WATCH_MEDIA_PAINTED.with(|painted| painted.replace(false)) {
        hide_watch_media();
    }
}

pub(crate) fn hide_watch_media() {
    WATCH_MEDIA_PAINTED.with(|painted| painted.set(false));
    if WATCH_PLACEMENT.with(|last| last.borrow_mut().take().is_none()) {
        return;
    }
    #[cfg(windows)]
    if let Some(tx) = WATCH_COMMANDS.get() {
        let _ = tx.send(Cmd::Hide);
    }
    #[cfg(target_os = "macos")]
    macos::hide_watch();
    #[cfg(all(unix, not(target_os = "macos")))]
    linux::hide_watch();
}

pub(crate) fn place_chat_media(window: &Window, cx: &mut gpui::App, source: &str, area: Bounds<Pixels>) {
    let clip = window.content_mask().bounds;
    let visible = area.intersect(&clip);
    if visible.size.width <= gpui::px(0.0) || visible.size.height <= gpui::px(0.0) { return; }
    CHAT_MEDIA_PAINTED.with(|painted| painted.set(true));
    place_stream(window, cx, source, area, clip, None);
}

/// Hides the player when it is showing the attachment preview's local video (the preview stopped asking for it).
pub(crate) fn hide_local_preview() {
    if LAST.with(|last| last.borrow().as_ref().is_some_and(|(source, _)| source.starts_with("local-video:"))) {
        hide();
    }
}

pub(crate) fn finish_chat_media_frame() {
    finish_watch_media_frame();
    audio::finish_frame();
    if CHAT_MEDIA_PAINTED.with(|painted| painted.replace(false)) {
        return;
    }
    if LAST.with(|last| last.borrow().as_ref().is_some_and(|(source, _)| {
        source.starts_with("chat-changelog:") || source.starts_with("sticker-video:")
    })) {
        hide();
    }
}

thread_local! { static LAST_CLIP: RefCell<Option<(f32,f32,f32,f32)>> = const { RefCell::new(None) }; }
thread_local! { static LAST_CUTS: RefCell<Vec<(f32,f32,f32,f32)>> = const { RefCell::new(Vec::new()) }; }

thread_local! { static LAST_NATIVE_CHAT_CUTS: RefCell<Vec<Frame>> = const { RefCell::new(Vec::new()) }; }

#[cfg(any(target_os = "macos", test))]
fn visible_media_rects(size: (f32, f32), clip: Option<Frame>, cuts: &[Frame]) -> Vec<Frame> {
    let (x, y, width, height) = clip.unwrap_or((0.0, 0.0, size.0, size.1));
    let mut visible = Vec::new();
    let left = x.max(0.0);
    let top = y.max(0.0);
    let right = (x + width).min(size.0);
    let bottom = (y + height).min(size.1);
    if left >= right || top >= bottom {
        return visible;
    }
    visible.push((left, top, right - left, bottom - top));
    for &(x, y, width, height) in cuts {
        visible = visible.into_iter().flat_map(|rect| {
            let (left, top, w, h) = rect;
            let right = left + w;
            let bottom = top + h;
            let cut_left = x.max(left);
            let cut_top = y.max(top);
            let cut_right = (x + width).min(right);
            let cut_bottom = (y + height).min(bottom);
            if cut_left >= cut_right || cut_top >= cut_bottom {
                return [rect, (0.0, 0.0, 0.0, 0.0), (0.0, 0.0, 0.0, 0.0), (0.0, 0.0, 0.0, 0.0)];
            }
            [
                (left, top, w, cut_top - top),
                (left, cut_bottom, w, bottom - cut_bottom),
                (left, cut_top, cut_left - left, cut_bottom - cut_top),
                (cut_right, cut_top, right - cut_right, cut_bottom - cut_top),
            ]
        }).filter(|rect| rect.2 > 0.0 && rect.3 > 0.0).collect();
    }
    visible
}

#[cfg(test)]
#[test]
fn media_clip_subtracts_overlapping_cuts_once() {
    let rects = visible_media_rects(
        (100.0, 100.0),
        Some((0.0, 10.0, 100.0, 80.0)),
        &[(20.0, 0.0, 40.0, 40.0), (40.0, 20.0, 40.0, 40.0)],
    );
    assert_eq!(rects.iter().map(|r| r.2 * r.3).sum::<f32>(), 5600.0);
    assert!(visible_media_rects((100.0, 100.0), None, &[(0.0, 0.0, 100.0, 100.0)]).is_empty());
}

fn overlay_cuts(area: Bounds<Pixels>, include_watch: bool) -> Vec<Frame> {
    let watch = include_watch.then(|| WATCH_OVERLAY.with(|overlay| overlay.get())).flatten();
    jubbio_ui::occluder::rects().into_iter().chain(watch).filter_map(|overlay| {
        let shared = overlay.intersect(&area);
        (shared.size.width > gpui::px(0.0) && shared.size.height > gpui::px(0.0)).then(|| (
            f32::from(shared.left() - area.left()), f32::from(shared.top() - area.top()),
            f32::from(shared.size.width), f32::from(shared.size.height),
        ))
    }).collect()
}

/// Shows `source` in the player over `area` (window coordinates). Called while painting; WebView2
/// runs a nested message loop while it builds the view, which must not happen inside the
/// application's borrow, so Windows does the work on its own thread. macOS embeds into the GPUI
/// NSView directly; Linux uses a GTK window on its own thread.
pub fn place(window: &Window, _cx: &mut gpui::App, source: &str, area: Bounds<Pixels>) {
    let rect = (
        f32::from(area.origin.x),
        f32::from(area.origin.y),
        f32::from(area.size.width),
        f32::from(area.size.height),
    );
    #[cfg(target_os = "macos")]
    // The HTML player's fullscreen button switches the whole GPUI window to native fullscreen; the
    // next paint sees the new viewport and resizes the view to it.
    if let Some(want) = macos::fullscreen_request() {
        if window.is_fullscreen() != want {
            window.toggle_fullscreen();
        }
    }
    #[cfg(target_os = "macos")]
    let host = {
        let viewport = window.viewport_size();
        (
            0.0,
            0.0,
            f32::from(viewport.width),
            f32::from(viewport.height),
        )
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let host = {
        let origin = window.bounds().origin;
        (f32::from(origin.x), f32::from(origin.y), 0.0, 0.0)
    };
    let mut unchanged = LAST.with(|last| {
        last.borrow()
            .as_ref()
            .is_some_and(|(url, at)| url == source && *at == rect)
    });
    #[cfg(not(windows))]
    {
        unchanged &= LAST_HOST.with(|last| *last.borrow() == Some(host));
    }
    let cuts = overlay_cuts(area, true);
    unchanged &= LAST_CUTS.with(|last| *last.borrow() == cuts);
    let chat_cuts = {
        let cuts = LAST_CHAT.with(|last| *last.borrow()).filter(|_| crate::stream_embed::StreamEmbed::is_source(source))
            .map(|((x, y, width, height), _)| overlay_cuts(
                Bounds::new(gpui::point(gpui::px(x), gpui::px(y)), gpui::size(gpui::px(width), gpui::px(height))),
                true,
            ))
            .unwrap_or_default();
        LAST_NATIVE_CHAT_CUTS.with(|last| {
            let mut last = last.borrow_mut();
            unchanged &= *last == cuts;
            last.clone_from(&cuts);
        });
        cuts
    };
    if unchanged {
        return;
    }
    LAST_CUTS.with(|last| *last.borrow_mut() = cuts.clone());
    LAST.with(|last| *last.borrow_mut() = Some((source.to_owned(), rect)));
    #[cfg(not(windows))]
    LAST_HOST.with(|last| *last.borrow_mut() = Some(host));
    let stream = crate::stream_embed::StreamEmbed::is_source(source);
    // A player scrolled partly under the chat header or the composer must be cut at the list's edge too.
    let clip = if stream || source.starts_with("chat-") {
        LAST_CLIP.with(|last| *last.borrow())
    } else {
        None
    };
    let chat = if stream {
        LAST_CHAT.with(|last| *last.borrow())
    } else {
        None
    };
    #[cfg(windows)]
    {
        use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        // `Window` has an inherent `window_handle() -> AnyWindowHandle` (GPUI's own id type) AND a
        // `raw_window_handle::HasWindowHandle` impl whose `window_handle()` returns the real OS handle.
        // The inherent one wins on `window.window_handle()`, so call the trait method explicitly.
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return;
        };
        let hwnd = win.hwnd.get();
        let source = source.to_owned();
        let _ = host().send(Cmd::Show(hwnd, source, rect, clip, chat, cuts, chat_cuts));
    }
    #[cfg(target_os = "macos")]
    {
        use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::AppKit(app) = handle.as_raw() else {
            return;
        };
        macos::place(app.ns_view.as_ptr() as isize, source, rect, clip, chat, (host.2, host.3), cuts, chat_cuts);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        // Wayland has no foreign child surface and ignores toplevel positioning, so only X11 gets
        // the overlaid GTK window; Wayland opens the source in the browser.
        let wayland = matches!(handle.as_raw(), RawWindowHandle::Wayland(_));
        linux::place(source, rect, (host.0, host.1), clip, chat, wayland, cuts, chat_cuts);
    }
}

#[cfg(windows)]
fn apply(hwnd: isize, source: &str, rect: (f32, f32, f32, f32)) {
    if std::env::var_os("JUBBIO_TRACE_VIDEO").is_some() {
        eprintln!("video: apply hwnd={hwnd:#x} rect={rect:?} source={source}");
    }
    PLAYER.with(|slot| {
        let mut slot = slot.borrow_mut();
        // Switching between kinds (audio pill, video, stream) builds a new window: a navigated view keeps showing
        // the previous page's last frame until the new one paints, which flashed the audio pill over the video.
        let kind = |source: &str| source.split_once(':').map_or("", |(kind, _)| kind).to_owned();
        if slot.as_ref().is_some_and(|player| player.source != source && kind(&player.source) != kind(source)) {
            if let Some(mut old) = slot.take() {
                if old.fullscreen {
                    exit_fullscreen(old.hwnd);
                }
                drop_chat(&mut old);
                let popup = old.hwnd;
                drop(old);
                destroy_popup(popup);
            }
        }
        if let Some(player) = slot.as_mut() {
            if player.source != source {
                if player.fullscreen {
                    exit_fullscreen(player.hwnd);
                }
                // Hide first: the popup is the one player window, so it would otherwise show the old page
                // (e.g. the audio pill that was playing) over the new source's rect while this one loads.
                player.loading = true;
                player.loading_since = Some(std::time::Instant::now());
                player.visible = false;
                let _ = player.view.set_visible(false);
                sync_popup(player.owner, player.hwnd, false);
                let _ = player.view.load_url(&player_url(source));
                player.source = source.to_owned();
                // A new source resets any fullscreen the previous clip was in.
                player.fullscreen = false;
            }
            // a page that never reports Finished must not leave the player hidden for good
            if player.loading && player.loading_since.is_some_and(|since| since.elapsed() > std::time::Duration::from_secs(3)) {
                player.loading = false;
            }
            if !player.visible && !player.loading {
                let _ = player.view.set_visible(true);
                player.visible = true;
            }
            // While the user is in fullscreen the IPC handler owns the bounds; the gallery's
            // geometry updates must not fight it (mirrors Slint's `!slot.fullscreen` guard).
            if player.rect != rect && !player.fullscreen {
                move_popup(
                    player.owner,
                    player.hwnd,
                    rect,
                    CLIP.with(|c| *c.borrow()),
                    player_corners(source),
                );
                layout_views(player, rect);
                player.rect = rect;
                player.base_rect = rect;
            }
            // a menu or popover opened / closed / moved over the player: rebuild the window region
            let cuts = CUTS.with(|cuts| cuts.borrow().clone());
            if player.cuts != cuts {
                player.cuts = cuts;
                if !player.fullscreen {
                    move_popup(player.owner, player.hwnd, player.rect, CLIP.with(|c| *c.borrow()), player_corners(source));
                }
            }
            sync_chat(player);
            return;
        }
        let Some(popup) = create_popup(hwnd, rect, CLIP.with(|c| *c.borrow()), player_corners(source), true) else {
            eprintln!("video player: the popup window could not be created");
            return;
        };
        let url = player_url(source);
        // VIDEO IPC: the HTML player posts `fs:on` / `fs:off` for its fullscreen button; Rust takes
        // the window borderless-fullscreen and resizes the WebView to the monitor, and restores
        // both on exit (mirrors `jubbio-native/src/webview.rs`'s `with_ipc_handler`).
        let builder = WebViewBuilder::new()
            .with_permission_handler(crate::os::permissions::webview);
        #[cfg(windows)]
        let builder = {
            use wry::WebViewBuilderExtWindows;
            builder.with_https_scheme(true)
        };
        let built = builder
            .with_bounds(bounds((0.0, 0.0, rect.2, rect.3)))
            .with_initialization_script_for_main_only(include_str!("../tools/stream-wheel.js"), false)
            .with_custom_protocol("embed".into(), |_id, request| page(&request))
            .with_ipc_handler(move |req: wry::http::Request<String>| {
                let msg = req.into_body();
                if let Ok(event) = serde_json::from_str::<serde_json::Value>(&msg) {
                    if event["type"] == "jubbio-feed-wheel" {
                        let allowed = PLAYER.with(|slot| {
                            slot.borrow().as_ref().is_some_and(|player| {
                                !player.fullscreen && crate::stream_embed::StreamEmbed::is_source(&player.source)
                            })
                        });
                        if allowed {
                            if let Some(delta) = event["dy"].as_f64() {
                                stream_scroll::push(delta as f32);
                            }
                        }
                        return;
                    }
                }
                PLAYER.with(|slot| {
                    let mut slot = slot.borrow_mut();
                    let Some(player) = slot.as_mut() else { return };
                    if msg == "dl" && !crate::stream_embed::StreamEmbed::is_source(&player.source) {
                        // saved straight to the Downloads folder (`download.rs`)
                        crate::download::start(&player.source, None);
                    } else if msg == "fs:on" {
                        player.base_rect = player.rect;
                        player.fullscreen = true;
                        let monitor = monitor_rect(player.hwnd);
                        enter_fullscreen(player.hwnd);
                        clear_round(player.hwnd);
                        layout_views(player, monitor);
                        player.rect = monitor;
                    } else if msg == "fs:off" {
                        player.fullscreen = false;
                        let br = player.base_rect;
                        exit_fullscreen(player.hwnd);
                        layout_views(player, br);
                        player.rect = br;
                    }
                });
            })
            .with_on_page_load_handler(|event, _url| {
                if matches!(event, wry::PageLoadEvent::Finished) {
                    PLAYER.with(|slot| {
                        if let Some(player) = slot.borrow_mut().as_mut() {
                            if player.loading {
                                player.loading = false;
                                player.visible = true;
                                let _ = player.view.set_visible(true);
                                sync_popup(player.owner, player.hwnd, true);
                            }
                        }
                    });
                }
            })
            .with_url(&url)
            .build_as_child(&Hwnd(popup));
        match built {
            Ok(view) => {
                let mut player = Player {
                    view,
                    chat: None,
                    source: source.to_owned(),
                    rect,
                    visible: true,
                    loading: false,
                    loading_since: None,
                    cuts: CUTS.with(|cuts| cuts.borrow().clone()),
                    base_rect: rect,
                    fullscreen: false,
                    hwnd: popup,
                    owner: hwnd,
                };
                sync_chat(&mut player);
                *slot = Some(player);
            }
            Err(error) => {
                destroy_popup(popup);
                eprintln!("video player: {error}");
            }
        }
    });
}

/// Stops the video and hides the view (the gallery closed or moved to another attachment).
pub fn hide() {
    stream_scroll::clear();
    LAST.with(|last| *last.borrow_mut() = None);
    LAST_CLIP.with(|last| *last.borrow_mut() = None);
    #[cfg(windows)]
    if let Some(tx) = COMMANDS.get() {
        let _ = tx.send(Cmd::Hide);
    }
    #[cfg(target_os = "macos")]
    macos::hide();
    #[cfg(all(unix, not(target_os = "macos")))]
    linux::hide();
}

#[cfg(windows)]
fn hide_now() {
    PLAYER.with(|slot| {
        let mut slot = slot.borrow_mut();
        // Leaving a video while it is fullscreen must restore the window first, or it stays
        // borderless-maximised after the gallery closes.
        if let Some(player) = slot.as_ref().filter(|p| p.fullscreen) {
            exit_fullscreen(player.hwnd);
        }
        // dropping the view ends playback; a new one is built the next time
        if let Some(mut player) = slot.take() {
            drop_chat(&mut player);
            let popup = player.hwnd;
            drop(player);
            destroy_popup(popup);
        }
    });
}

// ---------------------------------------------------------------------------
// The view lives on a thread of its own. WebView2 runs a nested message loop while it builds the
// view (and wry hands out callbacks on it); inside GPUI's own loop that re-enters the window
// procedure and aborts the process, so the view is built, driven and dropped on this thread,
// parented to the GPUI window.
// ---------------------------------------------------------------------------

#[cfg(windows)]
enum Cmd {
    Show(isize, String, Frame, Option<Frame>, Option<(Frame, Frame)>, Vec<Frame>, Vec<Frame>),
    Hide,
    /// The app channel's view (`app_host.rs`) shares this thread.
    App(app_host::AppCmd),
    /// The sound of voice messages (`audio.rs`), never shown.
    Audio(audio::Command),
}

#[cfg(windows)]
static COMMANDS: std::sync::OnceLock<std::sync::mpsc::Sender<Cmd>> = std::sync::OnceLock::new();
#[cfg(windows)]
static WATCH_COMMANDS: std::sync::OnceLock<std::sync::mpsc::Sender<Cmd>> = std::sync::OnceLock::new();

#[cfg(windows)]
fn host() -> &'static std::sync::mpsc::Sender<Cmd> {
    COMMANDS.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("video-view".into())
            .spawn(move || run_host(rx, true));
        tx
    })
}

#[cfg(windows)]
fn watch_host() -> &'static std::sync::mpsc::Sender<Cmd> {
    WATCH_COMMANDS.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().name("watch-together-view".into())
            .spawn(move || run_host(rx, false));
        tx
    })
}

#[cfg(windows)]
fn pump_messages() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
    };
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

#[cfg(windows)]
fn run_host(commands: std::sync::mpsc::Receiver<Cmd>, app_owner: bool) {
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(
            std::ptr::null(),
            windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
        );
    }
    loop {
        pump_messages();
        follow_owner();
        if app_owner {
            app_host::follow_owner();
        }
        match commands.recv_timeout(std::time::Duration::from_millis(8)) {
            Ok(Cmd::Show(hwnd, source, rect, clip, chat, cuts, chat_cuts)) => {
                CLIP.with(|region| *region.borrow_mut() = clip);
                CUTS.with(|current| *current.borrow_mut() = cuts);
                CHAT_PLACEMENT.with(|at| *at.borrow_mut() = chat);
                NATIVE_CHAT_CUTS.with(|current| *current.borrow_mut() = chat_cuts);
                apply(hwnd, &source, rect);
            }
            Ok(Cmd::Hide) => hide_now(),
            Ok(Cmd::App(command)) => app_host::run(command),
            Ok(Cmd::Audio(command)) => audio::apply(command),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

// ---------------------------------------------------------------------------
// Win32 borderless fullscreen for the video WebView (mirrors Slint's winit
// `set_fullscreen(Borderless)`): on `fs:on` the host window drops its frame and
// covers the monitor; on `fs:off` the saved style + rect are put back.
// ---------------------------------------------------------------------------

#[cfg(windows)]
thread_local! {
    /// Pre-fullscreen window style + placement, keyed implicitly by the single player window.
    static SAVED_WINDOW: RefCell<Option<SavedWindow>> = const { RefCell::new(None) };
}

#[cfg(windows)]
struct SavedWindow {
    style: isize,
    ex_style: isize,
    rect: (i32, i32, i32, i32),
}

/// The size of the monitor holding the window as `(0, 0, w, h)` in logical px, like every other
/// rect the views are laid out with (Windows reports the monitor in device px).
#[cfg(windows)]
fn monitor_rect(hwnd: isize) -> (f32, f32, f32, f32) {
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    };
    unsafe {
        let monitor = MonitorFromWindow(hwnd as _, MONITOR_DEFAULTTOPRIMARY);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let r = info.rcMonitor;
            // The WebView is parented to the window, so its bounds are window-relative: the
            // window will cover the monitor, so (0,0) + monitor size is the right child rect.
            let scale = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd as _).max(96) as f32 / 96.0;
            return (0.0, 0.0, (r.right - r.left) as f32 / scale, (r.bottom - r.top) as f32 / scale);
        }
    }
    (0.0, 0.0, 1.0, 1.0)
}

#[cfg(windows)]
fn enter_fullscreen(hwnd: isize) {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE, HWND_TOP,
        SWP_FRAMECHANGED, SWP_NOOWNERZORDER, WS_CAPTION, WS_EX_WINDOWEDGE, WS_OVERLAPPEDWINDOW, WS_THICKFRAME,
    };
    let hwnd = hwnd as HWND;
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let mut wr: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut wr);
        SAVED_WINDOW.with(|s| {
            *s.borrow_mut() = Some(SavedWindow {
                style,
                ex_style,
                rect: (wr.left, wr.top, wr.right - wr.left, wr.bottom - wr.top),
            })
        });
        // Drop the frame bits so the window paints edge to edge.
        let new_style = style & !((WS_OVERLAPPEDWINDOW | WS_CAPTION | WS_THICKFRAME) as isize);
        let new_ex = ex_style & !(WS_EX_WINDOWEDGE as isize);
        SetWindowLongPtrW(hwnd, GWL_STYLE, new_style);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            let r = info.rcMonitor;
            SetWindowPos(
                hwnd,
                HWND_TOP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_FRAMECHANGED | SWP_NOOWNERZORDER,
            );
        }
    }
}

#[cfg(windows)]
fn exit_fullscreen(hwnd: isize) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE, HWND_TOP, SWP_FRAMECHANGED, SWP_NOOWNERZORDER,
    };
    let hwnd = hwnd as HWND;
    SAVED_WINDOW.with(|s| {
        if let Some(saved) = s.borrow_mut().take() {
            unsafe {
                SetWindowLongPtrW(hwnd, GWL_STYLE, saved.style);
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, saved.ex_style);
                let (x, y, w, h) = saved.rect;
                SetWindowPos(hwnd, HWND_TOP, x, y, w, h, SWP_FRAMECHANGED | SWP_NOOWNERZORDER);
            }
        }
    });
}

// ---------------------------------------------------------------------------
// The view sits in a popup window of its own, owned by the GPUI window. The GPUI window is a
// composition window (`WS_EX_NOREDIRECTIONBITMAP`): a child window of it is created and visible but
// never shown over what GPUI draws, so the web view gets a top-level window laid over the video
// area instead, and follows the owner while it moves.
// ---------------------------------------------------------------------------

/// Physical screen rect `(x, y, w, h)` of `rect` (owner-relative logical px).
#[cfg(windows)]
fn screen_rect(owner: isize, rect: (f32, f32, f32, f32)) -> (i32, i32, i32, i32) {
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    let hwnd = owner as HWND;
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96) as f32;
        let scale = dpi / 96.0;
        let mut origin = POINT { x: 0, y: 0 };
        ClientToScreen(hwnd, &mut origin);
        (
            origin.x + (rect.0 * scale).round() as i32,
            origin.y + (rect.1 * scale).round() as i32,
            (rect.2 * scale).round().max(1.0) as i32,
            (rect.3 * scale).round().max(1.0) as i32,
        )
    }
}

#[cfg(windows)]
unsafe extern "system" fn popup_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    message: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(hwnd, message, wparam, lparam) }
}

/// The popup over `rect` of `owner`; its handle, or `None` when Windows refused.
#[cfg(windows)]
fn create_popup(owner: isize, rect: Frame, clip: Option<Frame>, corners: Corners, visible: bool) -> Option<isize> {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, RegisterClassExW, CS_HREDRAW, CS_VREDRAW, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
    };
    let class: Vec<u16> = "JubbioVideoHost\0".encode_utf16().collect();
    let (x, y, w, h) = screen_rect(owner, rect);
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let mut info: WNDCLASSEXW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        info.style = CS_HREDRAW | CS_VREDRAW;
        info.lpfnWndProc = Some(popup_proc);
        info.hInstance = instance;
        info.lpszClassName = class.as_ptr();
        RegisterClassExW(&info); // already registered: fine
        let popup = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class.as_ptr(),
            std::ptr::null(),
            WS_POPUP | if visible { WS_VISIBLE } else { 0 },
            x,
            y,
            w,
            h,
            owner as HWND,
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        if !popup.is_null() {
            round_popup(owner, popup as isize, w, h, clip, corners);
        }
        (!popup.is_null()).then_some(popup as isize)
    }
}

#[cfg(windows)]
fn move_popup(owner: isize, popup: isize, rect: (f32, f32, f32, f32), clip: Option<Frame>, corners: Corners) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
    let (x, y, w, h) = screen_rect(owner, rect);
    unsafe {
        SetWindowPos(
            popup as HWND,
            std::ptr::null_mut(),
            x,
            y,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        round_popup(owner, popup, w, h, clip, corners);
    }
}

#[cfg(windows)]
fn destroy_popup(popup: isize) {
    ROUNDED.with(|r| r.borrow_mut().remove(&popup));
    CUTS_APPLIED.with(|r| r.borrow_mut().remove(&popup));
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(popup as windows_sys::Win32::Foundation::HWND);
    }
}

#[cfg(windows)]
fn sync_popup(owner: isize, popup: isize, wanted: bool) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsIconic, IsWindowVisible, ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE,
    };
    unsafe {
        let up = IsIconic(owner as HWND) == 0 && wanted;
        let shown = IsWindowVisible(popup as HWND) != 0;
        if up != shown {
            ShowWindow(popup as HWND, if up { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}

#[cfg(windows)]
fn follow_owner() {
    PLAYER.with(|slot| {
        if let Some(player) = slot.borrow().as_ref() {
            if !player.fullscreen {
                move_popup(
                    player.owner,
                    player.hwnd,
                    player.rect,
                    CLIP.with(|c| *c.borrow()),
                    player_corners(&player.source),
                );
            }
            sync_popup(player.owner, player.hwnd, player.visible);
            if let Some(chat) = &player.chat {
                move_popup(player.owner, chat.hwnd, chat.rect, Some(chat.clip), chat.corners);
                sync_popup(player.owner, chat.hwnd, player.visible && !player.fullscreen);
            }
        }
    });
}

/// Corner radius of the player in logical px (the video frame of the gallery).
#[cfg_attr(not(windows), allow(dead_code))]
const CORNER: f32 = 12.0;

#[cfg(windows)]
thread_local! {
    /// Size the current window region was cut for, so it is only redone when the size changes.
    static ROUNDED: RefCell<std::collections::HashMap<isize,(i32,i32,Option<Frame>,Corners)>> = RefCell::new(std::collections::HashMap::new());
}

/// Cuts the popup to a rounded rectangle (a web view is a rectangular window; its corners come from
/// the window region). Windows has no anti-aliasing for regions, so the radius is kept small.
#[cfg(windows)]
fn round_popup(owner: isize, popup: isize, w: i32, h: i32, clip: Option<Frame>, corners: Corners) {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_AND, RGN_DIFF, RGN_OR,
    };
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;

    let cuts = if matches!(corners, Corners::Panel(_)) {
        NATIVE_CHAT_CUTS.with(|cuts| cuts.borrow().clone())
    } else {
        CUTS.with(|cuts| cuts.borrow().clone())
    };
    if ROUNDED.with(|r| r.borrow().get(&popup) == Some(&(w, h, clip, corners)))
        && CUTS_APPLIED.with(|applied| applied.borrow().get(&popup) == Some(&cuts))
    {
        return;
    }
    unsafe {
        let scale = GetDpiForWindow(owner as HWND).max(96) as f32 / 96.0;
        let radius = match corners {
            Corners::All => CORNER,
            Corners::Square => 0.0,
            Corners::Pill => h as f32 / scale / 2.0,
            Corners::Panel(radius) => f32::from(radius),
            Corners::Top => 16.0,
        };
        let diameter = (radius * 2.0 * scale).round() as i32;
        let region = if corners == Corners::Square {
            CreateRectRgn(0, 0, w, h)
        } else {
            CreateRoundRectRgn(0, 0, w + 1, h + 1, diameter, diameter)
        };
        if corners == Corners::Top {
            let square = CreateRectRgn(0, h - diameter / 2, w + 1, h + 1);
            CombineRgn(region, region, square, RGN_OR);
            DeleteObject(square as _);
        }
        if let Some((x, y, width, height)) = clip {
            let visible = CreateRectRgn(
                (x * scale).round() as i32,
                (y * scale).round() as i32,
                ((x + width) * scale).round() as i32,
                ((y + height) * scale).round() as i32,
            );
            CombineRgn(region, region, visible, RGN_AND);
            DeleteObject(visible as _);
        }
        // menus and popovers painted over the player stay visible: their rectangles are cut out
        for (x, y, width, height) in &cuts {
            let hole = CreateRectRgn(
                (x * scale).floor() as i32,
                (y * scale).floor() as i32,
                ((x + width) * scale).ceil() as i32,
                ((y + height) * scale).ceil() as i32,
            );
            CombineRgn(region, region, hole, RGN_DIFF);
            DeleteObject(hole as _);
        }
        // the window owns the region from here on
        SetWindowRgn(popup as HWND, region, 1);
    }
    ROUNDED.with(|r| r.borrow_mut().insert(popup, (w, h, clip, corners)));
    CUTS_APPLIED.with(|applied| applied.borrow_mut().insert(popup, cuts));
}

/// Fullscreen is a plain rectangle again.
#[cfg(windows)]
fn clear_round(popup: isize) {
    unsafe {
        windows_sys::Win32::Graphics::Gdi::SetWindowRgn(
            popup as windows_sys::Win32::Foundation::HWND,
            std::ptr::null_mut(),
            1,
        );
    }
    ROUNDED.with(|r| r.borrow_mut().remove(&popup));
}
