#[cfg(windows)]
use super::projection::{Event, Projection};
use super::Bridge;
#[cfg(unix)]
#[path = "webkit.rs"]
mod webkit;
#[cfg(windows)]
use std::sync::atomic::Ordering;
use std::{
    borrow::Cow,
    sync::{Arc, Mutex, Weak},
};
use wry::{
    http::{Request, Response},
    WebViewBuilder,
};

#[cfg(windows)]
const ORIGIN: &str = "https://jubbioroom.localhost/";
#[cfg(not(windows))]
const ORIGIN: &str = "jubbioroom://localhost/";

static ACTIVE: Mutex<Weak<Bridge>> = Mutex::new(Weak::new());

pub(super) fn register(bridge: &Arc<Bridge>) {
    *ACTIVE.lock().unwrap() = Arc::downgrade(bridge);
}

pub(super) fn unregister(id: u64) {
    let mut slot = ACTIVE.lock().unwrap();
    if slot.upgrade().is_some_and(|v| v.id == id) {
        *slot = Weak::new();
    }
}

pub(super) fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    include!(concat!(env!("OUT_DIR"), "/social_assets.rs"))
}

type Reply = Response<Cow<'static, [u8]>>;

fn empty(status: u16) -> Reply {
    Response::builder().status(status).body(Cow::Borrowed(&[][..])).unwrap()
}

// WebCodecs consumes tightly packed I420. WebRTC may pad each plane.
// Borrow the current frame only for this copy, never on the capture worker.
fn pack_i420(width: u32, height: u32, planes: [(&[u8], u32); 3]) -> Option<Vec<u8>> {
    let mut bytes = vec![0; super::i420::size(width, height)?];
    super::i420::pack_into(width, height, planes, &mut bytes)?;
    Some(bytes)
}

fn latest(bridge: &Bridge, identity: &str) -> Option<Arc<gpui::RenderImage>> {
    let poster = bridge
        .screen
        .lock()
        .unwrap()
        .as_ref()
        .filter(|(who, _)| who == identity)?
        .1
        .clone();
    Some(
        poster
            .stream()
            .map(|s| s.frame(std::time::Instant::now(), true).image)
            .unwrap_or(poster),
    )
}

// Wake the existing WebView thread at the decoded cadence. A stalled
// renderer holds at most one wakeup, never a queue of decoded frames.
pub(crate) fn screen_ready() {
    let Some(bridge) = ACTIVE.try_lock().ok().and_then(|slot| slot.upgrade()) else {
        return;
    };
    #[cfg(unix)]
    if let Ok(wake) = bridge.frame_pump.try_lock() {
        if let Some(thread) = wake.as_ref() {
            thread.unpark();
        }
    };
    #[cfg(windows)]
    if bridge.streaming.load(Ordering::Relaxed) && !bridge.pending.swap(true, Ordering::AcqRel) {
        super::app_host::projection(bridge.id, Event::Frame);
    }
}

#[cfg(windows)]
fn projection_event(msg: &serde_json::Value) -> Option<Event> {
    let token = u32::try_from(msg["token"].as_u64()?).ok()?;
    match msg["op"].as_str()? {
        "start" => {
            let id = msg["identity"].as_str()?;
            if id.is_empty() || id.len() > 256 {
                return None;
            }
            Some(Event::Start {
                identity: id.to_owned(),
                token,
            })
        }
        "stop" => Some(Event::Stop { token }),
        "ack" => Some(Event::Ack {
            token,
            seq: u32::try_from(msg["seq"].as_u64()?).ok()?,
        }),
        _ => None,
    }
}

#[cfg(windows)]
pub(crate) fn project(id: u64, event: Event, view: &wry::WebView, current: &mut Option<Projection>, visible: bool) {
    let Some(bridge) = ACTIVE.lock().unwrap().upgrade().filter(|b| b.id == id) else {
        return;
    };
    match event {
        Event::Frame => bridge.pending.store(false, Ordering::Release),
        Event::Start { identity, token } => {
            bridge.pending.store(false, Ordering::Release);
            *current = Projection::new(view, identity, token);
            bridge.streaming.store(current.is_some(), Ordering::Release);
            if current.is_none() {
                Projection::fallback(view, token);
                return;
            }
        }
        Event::Stop { token } => {
            if current.as_ref().is_some_and(|p| p.token == token) {
                bridge.streaming.store(false, Ordering::Release);
                *current = None;
            }
            return;
        }
        Event::Ack { token, seq } => {
            if !current.as_mut().is_some_and(|p| p.ack(token, seq)) {
                return;
            }
        }
    }
    if !visible {
        return;
    }
    let Some(p) = current.as_mut() else { return };
    let Some(frame) = latest(&bridge, &p.identity) else {
        return;
    };
    let ok = frame.planar_image().and_then(|image| {
        let (w, h) = image.dimensions();
        p.present(frame.id.0 as u64, w, h, image.bt709(), image.planes())
    });
    if ok.is_none() {
        bridge.streaming.store(false, Ordering::Release);
        Projection::fallback(view, p.token);
        *current = None;
    }
}

fn serve(bridge: &Bridge, request: Request<Vec<u8>>) -> Reply {
    let path = request.uri().path();
    if request.method() != "GET" {
        return empty(405);
    }
    if let Some(id) = path.strip_prefix("/frame/") {
        let Some(frame) = latest(bridge, id) else {
            return empty(204);
        };
        if request.uri().query().and_then(|q| q.strip_prefix("last=")) == Some(&frame.id.0.to_string()) {
            return empty(204);
        }
        let size = frame.size(0);
        let planar = if request.headers().get("x-format").is_some_and(|format| format == "I420") {
            frame.planar_image().and_then(|image| {
                let (width, height) = image.dimensions();
                pack_i420(width, height, image.planes())
                    .map(|pixels| (pixels, if image.bt709() { "I420-709" } else { "I420-601" }))
            })
        } else {
            None
        };
        let Some((bytes, format)) = planar.or_else(|| frame.as_bytes(0).map(|data| (data.to_vec(), "BGRA"))) else {
            return empty(204);
        };
        return Response::builder()
            .header("Content-Type", "application/octet-stream")
            .header("x-format", format)
            .header("Cache-Control", "no-store")
            .header("x-width", size.width.0.to_string())
            .header("x-height", size.height.0.to_string())
            .header("x-frame", frame.id.0.to_string())
            .body(Cow::Owned(bytes))
            .unwrap();
    }
    let Some((mime, bytes)) = asset(if path == "/" { "/index.html" } else { path }) else {
        return empty(404);
    };
    Response::builder()
        .header("Content-Type", mime)
        .header("X-Content-Type-Options", "nosniff")
        .header("Content-Security-Policy", "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob: https:; media-src 'self' blob:; font-src 'self' data:; connect-src 'self' https: wss: blob: data:; worker-src 'self' blob:; object-src 'none'; frame-src https://www.youtube.com/embed/; base-uri 'none'; form-action 'none'")
        .body(Cow::Borrowed(bytes)).unwrap()
}

pub(crate) fn builder<'a>(session: u64) -> Option<WebViewBuilder<'a>> {
    let bridge = ACTIVE.lock().unwrap().upgrade().filter(|b| b.id == session)?;
    let ipc = bridge.clone();
    let builder = WebViewBuilder::new();
    #[cfg(target_os = "macos")]
    let builder = builder.with_initialization_script("window.jubbioMacPointer = true");
    #[cfg(all(test, windows))]
    let builder = if super::probe::enabled() {
        builder.with_initialization_script(include_str!("../../../tools/social/projection-test.js"))
    } else {
        builder
    };
    #[cfg(debug_assertions)]
    let builder = if crate::bench::requested().is_some()
        && std::env::var("JUBBIO_VOICE_PREVIEW").is_ok_and(|v| v.contains("social"))
    {
        builder.with_initialization_script(include_str!("../../../tools/social/bench.js"))
    } else {
        builder
    };
    #[cfg(windows)]
    let builder = builder.with_custom_protocol("jubbioroom".to_owned(), move |_, request| serve(&bridge, request));
    #[cfg(unix)]
    let builder = webkit::install(builder, bridge);
    Some(
        builder
            .with_background_color((29, 28, 33, 255))
            .with_permission_handler(|_| wry::PermissionResponse::Deny)
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .with_navigation_handler(|target| target == ORIGIN)
            .with_ipc_handler(move |request| {
                if request.uri().to_string() != ORIGIN || request.body().len() > 65536 {
                    return;
                }
                if let Ok(msg) = serde_json::from_str::<serde_json::Value>(request.body()) {
                    #[cfg(target_os = "macos")]
                    if msg["type"] == "roomPointer" {
                        if let Some(token) = msg["token"].as_u64().and_then(|n| u32::try_from(n).ok()) {
                            super::app_host::set_room_pointer(ipc.id, token);
                        }
                        return;
                    }
                    #[cfg(windows)]
                    if msg["type"] == "projection" {
                        if let Some(event) = projection_event(&msg) {
                            super::app_host::projection(ipc.id, event);
                        }
                        return;
                    }
                    if msg["type"] == "ready" {
                        #[cfg(target_os = "macos")]
                        super::app_host::set_room_pointer(ipc.id, 0);
                        // GPUI may have nothing to repaint after first placement. Answer
                        // from the latest snapshot, including on a WebView reload.
                        let mut state = ipc.state.lock().unwrap();
                        state.1 = true;
                        super::app_host::eval(ipc.id, format!("window.nativeRoom?.([{}])", state.0));
                        return;
                    }
                    #[cfg(debug_assertions)]
                    if msg["type"] == "bench" && crate::bench::requested().is_some() {
                        eprintln!("Social WebGL {}", msg["data"]);
                        return;
                    }
                    #[cfg(all(test, windows))]
                    if super::probe::enabled() && msg["type"] != "projectionStats" {
                        return;
                    }
                    let _ = ipc.messages.try_send(msg);
                }
            })
            .with_url(ORIGIN),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projection_packs_padded_planes_without_leaking_padding() {
        let planes: [(&[u8], u32); 3] = [(&[1, 2, 255, 3, 4, 255], 3), (&[5, 255], 2), (&[6, 255], 2)];
        assert_eq!(pack_i420(2, 2, planes).unwrap(), vec![1, 2, 3, 4, 5, 6]);
        assert!(pack_i420(4, 2, planes).is_none());
        assert!(pack_i420(1, 2, planes).is_none());
    }

    #[test]
    fn only_bundled_files_are_available() {
        assert_eq!(asset("/index.html").unwrap().0, "text/html; charset=utf-8");
        for room in ["konak", "camp", "cinema", "library"] {
            assert!(asset(&format!("/rooms/{room}.webp")).is_some());
        }
        assert!(asset("/../Cargo.toml").is_none());
        assert!(asset("/assets.txt").is_none());
    }
}
