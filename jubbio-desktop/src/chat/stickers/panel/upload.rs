use super::*;
use std::{io::Read, path::Path};

fn too_large(video: bool, bytes: u64) -> String {
    if video {
        tr("stickers.videoTooLarge").to_owned()
    } else {
        crate::i18n::format("stickers.imageTooLarge", &[("size", &bytes.div_ceil(1024).to_string())])
    }
}

pub(super) fn read_sticker(path: &Path) -> Result<Upload, String> {
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let (name, mime, max) = match extension.as_str() {
        "mp4" => ("sticker.mp4", "video/mp4", 8 << 20),
        "webm" => ("sticker.webm", "video/webm", 8 << 20),
        "png" | "apng" => ("sticker.png", "image/png", 512 << 10),
        _ => return Err(tr("stickers.fileUnsupported").into()),
    };
    let video = mime.starts_with("video/");
    let file = std::fs::File::open(path).map_err(|_| tr("stickers.fileReadError"))?;
    if let Ok(meta) = file.metadata() {
        if meta.len() > max {
            return Err(too_large(video, meta.len()));
        }
    }
    // Limit the read even if the file grows after the metadata check.
    let mut bytes = Vec::new();
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| tr("stickers.fileReadError"))?;
    if bytes.is_empty() {
        return Err(tr("stickers.fileEmpty").into());
    }
    if bytes.len() as u64 > max {
        return Err(too_large(video, bytes.len() as u64));
    }
    if video {
        let valid = match mime {
            "video/mp4" => bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && &bytes[8..12] != b"qt  ",
            _ => {
                bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
                    && bytes[..bytes.len().min(256)].windows(4).any(|w| w == b"webm")
            }
        };
        if !valid {
            return Err(tr("stickers.videoError").into());
        }
    } else {
        let (width, height) = image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png)
            .into_dimensions()
            .map_err(|_| tr("stickers.imageError"))?;
        if (width, height) != (320, 320) {
            return Err(crate::i18n::format(
                "stickers.imageDimensions",
                &[("width", &width.to_string()), ("height", &height.to_string())],
            ));
        }
    }
    Ok(Upload::new(name, mime, bytes))
}

pub(super) fn warning(message: &str) -> Div {
    let color = crate::theme::tw::red_500();
    div()
        .w_full()
        .flex_none()
        .flex()
        .items_start()
        .gap(px(8.0))
        .p(px(10.0))
        .rounded(px(10.0))
        .bg(crate::theme::alpha(color, 0.09))
        .child(icon("icons/solar-danger-circle-bold.svg", 17.0, color))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.0))
                .text_color(Theme::text_primary())
                .child(message.to_owned()),
        )
}
