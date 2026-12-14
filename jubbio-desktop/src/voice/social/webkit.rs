//! WKWebView and WebKitGTK have no WebView2 shared-buffer API. Hold two
//! outstanding reads so the next frame can cross the scheme while WebKit
//! finishes the previous one. Only the selected publication can be read.
use super::{empty, latest, serve, Bridge, Reply};
use std::{
    borrow::Cow,
    sync::{mpsc, Arc, Weak},
    thread,
    time::{Duration, Instant},
};
use wry::{http::Response, RequestAsyncResponder, WebViewBuilder};

struct Job {
    identity: String,
    subscription: String,
    needed_width: u32,
    response: RequestAsyncResponder,
}

pub(super) fn install<'a>(builder: WebViewBuilder<'a>, bridge: Arc<Bridge>) -> WebViewBuilder<'a> {
    // Mesa's CPU rasterizer pays the full MSAA cost for the whole room.
    // Keep hardware-backed contexts on the usual antialiasing policy.
    #[cfg(target_os = "linux")]
    let builder = if std::env::var("LIBGL_ALWAYS_SOFTWARE")
        .is_ok_and(|s| matches!(s.to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        || std::env::var("GALLIUM_DRIVER").is_ok_and(|s| matches!(s.as_str(), "llvmpipe" | "softpipe" | "swrast"))
    {
        builder.with_initialization_script("window.__jubbioSoftwareGL = true")
    } else {
        builder
    };
    let (tx, rx) = mpsc::sync_channel::<Job>(2);
    let owner = Arc::downgrade(&bridge);
    let Ok(worker) = thread::Builder::new()
        .name("room-planes".into())
        .spawn(move || pump(rx, owner))
    else {
        return builder.with_custom_protocol("jubbioroom".into(), move |_, request| serve(&bridge, request));
    };
    *bridge.frame_pump.lock().unwrap() = Some(worker.thread().clone());
    builder
        .with_initialization_script("window.__jubbioPlanar = true")
        .with_asynchronous_custom_protocol("jubbioroom".into(), move |_, request, response| {
            if let Some(id) = request.uri().path().strip_prefix("/planes/") {
                if request.method() != "GET" || id.is_empty() || id.len() > 256 {
                    response.respond(empty(400));
                    return;
                }
                let Some(key) = request
                    .uri()
                    .query()
                    .and_then(|q| q.split('&').next())
                    .and_then(|q| q.strip_prefix("view="))
                    .filter(|s| !s.is_empty() && s.len() <= 20 && s.bytes().all(|c| c.is_ascii_digit()))
                else {
                    response.respond(empty(400));
                    return;
                };
                let job = Job {
                    identity: id.into(),
                    subscription: key.into(),
                    needed_width: request
                        .uri()
                        .query()
                        .and_then(|q| q.split('&').find_map(|part| part.strip_prefix("width=")))
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0),
                    response,
                };
                match tx.try_send(job) {
                    Ok(()) => (),
                    Err(mpsc::TrySendError::Full(job)) => job.response.respond(empty(204)),
                    Err(mpsc::TrySendError::Disconnected(job)) => job.response.respond(empty(503)),
                }
            } else {
                response.respond(serve(&bridge, request));
            }
        })
}

fn pump(rx: mpsc::Receiver<Job>, bridge: Weak<Bridge>) {
    let mut last: Option<(String, usize, usize)> = None;
    let mut sequence = 0u32;
    for job in rx {
        let deadline = Instant::now() + Duration::from_millis(250);
        let reply = loop {
            let Some(owner) = bridge.upgrade() else {
                break empty(410);
            };
            let current = latest(&owner, &job.identity);
            drop(owner);
            if let Some(frame) = current {
                let Some(image) = frame.planar_image() else {
                    break empty(415);
                };
                let (w, h) = image.dimensions();
                let factor = super::super::i420::scale_for(w, h, job.needed_width);
                let stamp = (job.subscription.as_str(), frame.id.0, factor);
                if last.as_ref().map(|(key, id, scale)| (key.as_str(), *id, *scale)) != Some(stamp) {
                    last = Some((job.subscription.clone(), frame.id.0, factor));
                    sequence = sequence.wrapping_add(1);
                    break packet(w, h, sequence, image.bt709(), job.needed_width, image.planes())
                        .unwrap_or_else(|| empty(415));
                }
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break empty(204);
            }
            thread::park_timeout(remaining);
        };
        job.response.respond(reply);
    }
}

// Keep the dimensions and ordering in the body. Older WebKit scheme
// handlers don't consistently expose custom headers to fetch().
fn packet(w: u32, h: u32, seq: u32, hd: bool, needed_width: u32, planes: [(&[u8], u32); 3]) -> Option<Reply> {
    let bytes = super::super::i420::projection_packet(w, h, seq, hd, needed_width, planes)?;
    Response::builder()
        .header("Content-Type", "application/octet-stream")
        .header("Cache-Control", "no-store")
        .body(Cow::Owned(bytes))
        .ok()
}
