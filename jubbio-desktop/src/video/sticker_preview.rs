//! The upload dialog is the only place that decodes the original movie. Keep a weak
//! reference to the current selection, never a second file or a list of local paths.
use super::*;
use crate::rest::Upload;
use std::sync::{Arc, Mutex, Weak};

static CURRENT: Mutex<Option<(u64, Weak<Upload>)>> = Mutex::new(None);

pub(crate) fn register(file: &Arc<Upload>) -> String {
    let key = crate::navigation::next_request_epoch();
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, Arc::downgrade(file)));
    format!("sticker-video:{key}")
}

pub(super) fn html(key: u64) -> Response<Cow<'static, [u8]>> {
    let html = format!(
        r#"<!doctype html><meta charset="utf-8">
        <meta http-equiv="Content-Security-Policy" content="default-src 'none'; media-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'">
        <style>body{{margin:0;background:#19191c}}video{{display:block;width:100vw;height:100vh;object-fit:contain}}</style>
        <video src="/sticker-preview/{key}" autoplay muted loop playsinline disablepictureinpicture
        ontimeupdate="if(this.currentTime>=5)this.currentTime=0"></video>"#
    );
    Response::builder()
        .header("Content-Type", "text/html; charset=utf-8")
        .header("Cache-Control", "no-store")
        .body(Cow::Owned(html.into_bytes()))
        .unwrap_or_default()
}

pub(super) fn serve(key: u64, request: &wry::http::Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let file = CURRENT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|(id, _)| *id == key)
        .and_then(|(_, f)| f.upgrade());
    let Some(file) = file.filter(|f| !f.bytes.is_empty()) else {
        return Response::builder()
            .status(404)
            .body(Cow::Borrowed(&[][..]))
            .unwrap_or_default();
    };
    let len = file.bytes.len();
    let range = request
        .headers()
        .get("range")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("bytes="))
        .and_then(|r| r.split_once('-'));
    let mut response = Response::builder()
        .header("Content-Type", file.content_type.as_str())
        .header("Accept-Ranges", "bytes")
        .header("Cache-Control", "no-store");
    let mut bytes = &file.bytes[..];
    if let Some((first, last)) = range {
        let start = first.parse::<usize>().unwrap_or(0);
        let end = last.parse::<usize>().unwrap_or(len - 1).min(len - 1);
        if start > end {
            return response
                .status(416)
                .header("Content-Range", format!("bytes */{len}"))
                .body(Cow::Borrowed(&[][..]))
                .unwrap_or_default();
        }
        response = response
            .status(206)
            .header("Content-Range", format!("bytes {start}-{end}/{len}"));
        bytes = &bytes[start..=end];
    }
    response
        .header("Content-Length", bytes.len())
        .body(Cow::Owned(bytes.to_vec()))
        .unwrap_or_default()
}

#[test]
fn sticker_preview_serves_only_the_current_selection() {
    let file = Arc::new(Upload::new("test.webm", "video/webm", vec![1, 2, 3, 4]));
    let key = register(&file).strip_prefix("sticker-video:").unwrap().parse().unwrap();
    let request = wry::http::Request::builder()
        .header("Range", "bytes=1-2")
        .body(vec![])
        .unwrap();
    let response = serve(key, &request);
    assert_eq!(response.status(), 206);
    assert_eq!(response.body().as_ref(), &[2, 3]);
    drop(file);
    assert_eq!(serve(key, &request).status(), 404);
}
