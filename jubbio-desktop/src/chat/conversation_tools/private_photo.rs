//! Private-photo bytes never pass through the attachment, image URL or retry systems.
use super::model::Scope;
use image::{ImageFormat, ImageReader, RgbaImage};
use std::{
    collections::HashMap,
    io::{Cursor, Read},
    path::Path,
};

pub(super) const MAX_BYTES: usize = 4 << 20;

fn validated(raw: &[u8]) -> Option<ImageFormat> {
    if raw.is_empty() || raw.len() > MAX_BYTES {
        return None;
    }
    let kind = image::guess_format(raw).ok()?;
    if !matches!(kind, ImageFormat::Jpeg | ImageFormat::Png) {
        return None;
    }
    let (w, h) = ImageReader::with_format(Cursor::new(raw), kind)
        .into_dimensions()
        .ok()?;
    (w > 0 && h > 0 && w <= 8192 && h <= 8192 && w * h <= 16_000_000).then_some(kind)
}

pub fn read_upload(path: &Path) -> Option<(String, Vec<u8>)> {
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut raw = Vec::new();
    file.take((MAX_BYTES + 1) as u64).read_to_end(&mut raw).ok()?;
    multipart(&raw)
}
fn multipart(raw: &[u8]) -> Option<(String, Vec<u8>)> {
    let extension = match validated(raw)? {
        ImageFormat::Jpeg => "jpeg",
        ImageFormat::Png => "png",
        _ => return None,
    };
    let boundary = "----JubbioDMPrivateImage-6ea0caa7e9";
    if raw.windows(boundary.len()).any(|s| s == boundary.as_bytes()) {
        return None;
    }
    let mut data=format!("--{boundary}\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"photo.{extension}\"\r\nContent-Type: image/{extension}\r\n\r\n").into_bytes();
    data.extend_from_slice(raw);
    data.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Some((format!("multipart/form-data; boundary={boundary}"), data))
}

pub fn decode(content_type: &str, bytes: &[u8]) -> Option<RgbaImage> {
    if content_type.split(';').next()?.trim() != "image/jpeg" || validated(bytes)? != ImageFormat::Jpeg {
        return None;
    }
    let mut pixels = image::load_from_memory_with_format(bytes, ImageFormat::Jpeg)
        .ok()?
        .into_rgba8();
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(pixels)
}

/// Holds identifiers only. Account resets clear this in-memory fence. The server's atomic
/// consume operation enforces one-time access across sessions, restarts and devices.
#[derive(Default)]
pub struct Opens {
    // A late server confirmation may update history, but never re-open a closed viewer.
    spent: HashMap<(i64, String, String), Attempt>,
    pending: Option<(Scope, String, u64)>,
}
struct Attempt {
    session: u64,
    request: u64,
    confirmed: bool,
}
impl Opens {
    fn key(scope: &Scope, id: &str) -> (i64, String, String) {
        (scope.me, scope.channel.clone(), id.into())
    }
    pub fn spent(&self, scope: &Scope, id: &str) -> bool {
        self.spent.contains_key(&Self::key(scope, id))
    }
    pub fn confirmed(&self, scope: &Scope, id: &str) -> bool {
        self.spent.get(&Self::key(scope, id)).is_some_and(|a| a.confirmed)
    }
    pub fn begin(&mut self, scope: &Scope, id: &str, request: u64) -> bool {
        if self.pending.is_some() || self.spent(scope, id) {
            return false;
        }
        self.spent.insert(
            Self::key(scope, id),
            Attempt {
                session: scope.session,
                request,
                confirmed: false,
            },
        );
        self.pending = Some((scope.clone(), id.into(), request));
        true
    }
    pub fn finish(&mut self, scope: &Scope, id: &str, request: u64, status: Option<u16>) -> bool {
        let key = Self::key(scope, id);
        let Some(attempt) = self
            .spent
            .get_mut(&key)
            .filter(|a| a.session == scope.session && a.request == request)
        else {
            return false;
        };
        if matches!(status, Some(200 | 410)) {
            attempt.confirmed = true;
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|(s, m, r)| s == scope && m == id && *r == request)
        {
            self.pending = None;
            // Authentication, relationship checks and throttling precede the atomic DELETE.
            // A rejected attempt requires fresh user confirmation, never an automatic retry.
            // The handler also reports SQL/scan errors as 400, so keep those fenced along
            // with transport errors, a cancelled request or any unrecognized response.
            if matches!(status, Some(401 | 403 | 429 | 503)) && !attempt.confirmed {
                self.spent.remove(&key);
            }
            true
        } else {
            false
        }
    }
    pub fn close(&mut self) {
        self.pending = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn encoded(kind: ImageFormat) -> Vec<u8> {
        let image = image::RgbImage::from_pixel(3, 2, image::Rgb([220, 78, 11]));
        let mut out = Cursor::new(Vec::new());
        image.write_to(&mut out, kind).unwrap();
        out.into_inner()
    }
    #[test]
    fn private_form_and_decode_are_bounded_and_metadata_free() {
        let jpeg = encoded(ImageFormat::Jpeg);
        let png = encoded(ImageFormat::Png);
        let (ty, raw) = multipart(&png).unwrap();
        assert!(ty.starts_with("multipart/form-data; boundary="));
        assert!(String::from_utf8_lossy(&raw).contains("name=\"photo\"; filename=\"photo.png\""));
        assert!(multipart(&vec![0; MAX_BYTES + 1]).is_none());
        assert!(multipart(b"data:image/png").is_none());
        assert!(decode("text/plain", &jpeg).is_none());
        assert!(decode("image/jpeg", &png).is_none());
        let image = decode("image/jpeg", &jpeg).unwrap();
        assert_eq!(image.dimensions(), (3, 2));
        assert!(image[(0, 0)][2] > image[(0, 0)][0]);
    }
    #[test]
    fn only_an_explicit_preconsumption_rejection_permits_a_new_confirmation() {
        let scope = Scope {
            session: 5,
            me: 11,
            channel: "9".into(),
            peer: Some(12),
        };
        for status in [401, 403, 429, 503] {
            let mut opens = Opens::default();
            assert!(opens.begin(&scope, "88", 1));
            assert!(opens.finish(&scope, "88", 1, Some(status)));
            assert!(!opens.spent(&scope, "88"));
            assert!(opens.begin(&scope, "88", 2));
            assert!(!opens.finish(&scope, "88", 1, Some(status)));
            assert!(opens.spent(&scope, "88"));
            assert!(opens.finish(&scope, "88", 2, Some(410)));
            assert!(opens.confirmed(&scope, "88"));
            assert!(!opens.begin(&scope, "88", 3));
        }
        for status in [None, Some(400), Some(408), Some(500), Some(502), Some(504)] {
            let mut opens = Opens::default();
            assert!(opens.begin(&scope, "88", 1));
            assert!(opens.finish(&scope, "88", 1, status));
            assert!(!opens.confirmed(&scope, "88"));
            assert!(!opens.begin(&scope, "88", 2));
        }
    }
    #[test]
    fn closing_before_confirmation_can_only_record_the_original_server_receipt() {
        let scope = Scope {
            session: 5,
            me: 11,
            channel: "9".into(),
            peer: Some(12),
        };
        for status in [200, 410] {
            let mut opens = Opens::default();
            assert!(opens.begin(&scope, "88", 1));
            opens.close();
            assert!(!opens.finish(&scope, "88", 2, Some(status)));
            assert!(!opens.finish(
                &Scope {
                    session: 9,
                    ..scope.clone()
                },
                "88",
                1,
                Some(status)
            ));
            assert!(!opens.confirmed(&scope, "88"));
            assert!(!opens.finish(&scope, "88", 1, Some(status)));
            assert!(opens.confirmed(&scope, "88"));
            assert!(!opens.begin(&scope, "88", 3));
        }
    }
    #[test]
    fn stale_requests_and_repeat_opens_cannot_render() {
        let scope = Scope {
            session: 5,
            me: 11,
            channel: "9".into(),
            peer: Some(12),
        };
        let mut opens = Opens::default();
        assert!(opens.begin(&scope, "88", 1));
        assert!(!opens.begin(&scope, "88", 2));
        assert!(!opens.finish(
            &Scope {
                me: 10,
                ..scope.clone()
            },
            "88",
            1,
            Some(503)
        ));
        assert!(!opens.finish(
            &Scope {
                channel: "22".into(),
                ..scope.clone()
            },
            "88",
            1,
            Some(503)
        ));
        assert!(!opens.finish(
            &Scope {
                session: 7,
                ..scope.clone()
            },
            "88",
            1,
            Some(503)
        ));
        assert!(opens.finish(&scope, "88", 1, Some(200)));
        assert!(opens.confirmed(&scope, "88"));
        assert!(!opens.finish(&scope, "88", 1, Some(503)));
        opens.close();
        assert!(!opens.begin(&scope, "88", 3));
        assert!(opens.begin(&scope, "89", 4));
        opens.close();
        assert!(!opens.finish(&scope, "89", 4, Some(503)));
        assert!(!opens.begin(&scope, "89", 5));
    }
}
