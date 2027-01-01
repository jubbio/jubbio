//! Option pictures remain inline. No remote URLs or local paths enter poll data.
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{codecs::jpeg::JpegEncoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::{
    io::{Cursor, Read},
    path::Path,
};

const PREFIX: &str = "data:image/jpeg;base64,";
const MAX_FILE: u64 = 8 * 1024 * 1024;
// Two physical pixels per tile pixel. Keep the inline budget in sync with poll_images.go.
const MAX_SIDE: u32 = 384;
const MAX_DATA: usize = 48 * 1024;

pub fn load(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_FILE {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_FILE + 1).read_to_end(&mut bytes).ok()?;
    encode(&bytes)
}

fn source_fits(width: u32, height: u32) -> bool {
    (1..=16_384).contains(&width)
        && (1..=16_384).contains(&height)
        && u64::from(width) * u64::from(height) <= 24_000_000
}

fn encode(bytes: &[u8]) -> Option<String> {
    if bytes.len() as u64 > MAX_FILE {
        return None;
    }
    let format = image::guess_format(bytes).ok()?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP) {
        return None;
    }
    let mut decoder = ImageReader::with_format(Cursor::new(bytes), format)
        .into_decoder()
        .ok()?;
    let (w, h) = decoder.dimensions();
    if !source_fits(w, h) {
        return None;
    }
    let orientation = decoder.orientation().ok();
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    // Blend before resampling. Otherwise the hidden RGB channels of fully
    // transparent pixels can tint the edges of an icon in the JPEG.
    if image.color().has_alpha() {
        let mut rgba = image.into_rgba8();
        for pixel in rgba.pixels_mut().filter(|pixel| pixel[3] != 255) {
            let a = u16::from(pixel[3]);
            for component in &mut pixel.0[..3] {
                *component = ((u16::from(*component) * a + 255 * (255 - a) + 127) / 255) as u8;
            }
            pixel[3] = 255;
        }
        image = DynamicImage::ImageRgba8(rgba);
    }
    if w > MAX_SIDE || h > MAX_SIDE {
        image = image.resize(MAX_SIDE, MAX_SIDE, image::imageops::FilterType::Lanczos3);
    }
    // Preserve the appearance of phone photos without copying their EXIF data.
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    let mut rgb = image.into_rgb8();
    for side in [MAX_SIDE, 288, 192] {
        if rgb.width().max(rgb.height()) > side {
            rgb = DynamicImage::ImageRgb8(rgb)
                .resize(side, side, image::imageops::FilterType::Lanczos3)
                .into_rgb8();
        }
        for quality in [92, 82, 72] {
            let mut jpeg = Vec::new();
            JpegEncoder::new_with_quality(&mut jpeg, quality)
                .encode_image(&rgb)
                .ok()?;
            let data = format!("{PREFIX}{}", STANDARD.encode(jpeg));
            if data.len() <= MAX_DATA {
                return Some(data);
            }
        }
    }
    None
}

pub fn valid_alt(alt: &str) -> bool {
    (1..=160).contains(&alt.trim().chars().count()) && !alt.contains('\0')
}

pub fn is_inline(data: &str, alt: &str) -> bool {
    data.len() <= MAX_DATA && data.starts_with(PREFIX) && valid_alt(alt)
}

pub fn decode(data: &str, alt: &str) -> Option<Vec<u8>> {
    if !is_inline(data, alt) {
        return None;
    }
    let bytes = STANDARD.decode(data.strip_prefix(PREFIX)?).ok()?;
    let (w, h) = ImageReader::with_format(Cursor::new(&bytes), ImageFormat::Jpeg)
        .into_dimensions()
        .ok()?;
    ((1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h)).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_boundaries_are_checked_before_allocating_pixels() {
        assert!(source_fits(6_000, 4_000));
        assert!(source_fits(4_000, 6_000));
        assert!(!source_fits(6_000, 4_001));
        assert!(!source_fits(0, 1));
        assert!(source_fits(1, 16_384));
        assert!(!source_fits(16_385, 1));
        assert!(!source_fits(u32::MAX, u32::MAX));
    }

    #[test]
    fn transparent_pixel_colors_do_not_bleed_into_resized_thumbnails() {
        let src = image::RgbaImage::from_fn(768, 32, |x, _| {
            if x % 2 == 0 {
                image::Rgba([255, 0, 0, 0])
            } else {
                image::Rgba([0, 0, 255, 255])
            }
        });
        let mut bytes = Cursor::new(Vec::new());
        src.write_to(&mut bytes, ImageFormat::Png).unwrap();
        let data = encode(bytes.get_ref()).unwrap();
        let rgb = image::load_from_memory(&decode(&data, "Mavi").unwrap())
            .unwrap()
            .into_rgb8();
        let [r, g, b] = rgb.get_pixel(192, 8).0;
        assert!(r.abs_diff(g) < 8 && b > 240, "RGB {r} {g} {b}");
    }

    #[test]
    fn normalizes_limited_transparent_png_without_enlarging_or_leaking_metadata() {
        let image = image::RgbaImage::from_pixel(960, 480, image::Rgba([17, 52, 32, 0]));
        let mut bytes = Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::Png).unwrap();
        let data = encode(bytes.get_ref()).unwrap();
        let thumbnail = decode(&data, "Ada").unwrap();
        let output = image::load_from_memory_with_format(&thumbnail, ImageFormat::Jpeg)
            .unwrap()
            .into_rgb8();
        assert_eq!(output.dimensions(), (384, 192));
        assert!(output.get_pixel(10, 10).0.iter().all(|c| *c > 250));
        assert!(data.len() <= MAX_DATA);
        let mut png = Cursor::new(Vec::new());
        image::RgbImage::new(96, 48)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();
        let small = encode(png.get_ref()).unwrap();
        let small_bytes = decode(&small, "Preview").unwrap();
        assert_eq!(image::load_from_memory(&small_bytes).unwrap().width(), 96);
        assert!(decode(&small, "   ").is_none());
        assert!(decode(&small, &"ş".repeat(160)).is_some());
        assert!(decode(&small, &"ş".repeat(161)).is_none());
    }

    #[test]
    fn rotates_phone_jpeg_before_dropping_exif() {
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg)
            .encode_image(&image::RgbImage::new(48, 24))
            .unwrap();
        let mut phone = jpeg[..2].to_vec();
        // Exif/TIFF little-endian IFD with one orientation field (rotate 90 degrees).
        phone.extend_from_slice(b"\xff\xe1\x00\x22Exif\0\0II\x2a\0\x08\0\0\0\x01\0");
        phone.extend_from_slice(b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0");
        phone.extend_from_slice(&jpeg[2..]);
        let thumbnail = decode(&encode(&phone).unwrap(), "Telefon").unwrap();
        assert_eq!(
            image::load_from_memory(&thumbnail).unwrap().into_rgb8().dimensions(),
            (24, 48)
        );
        assert!(!thumbnail.windows(4).any(|b| b == b"Exif"));
    }

    #[test]
    fn detailed_webp_fits_the_inline_limit_without_changing_aspect() {
        let mut seed = 1_u32;
        let noise = image::RgbImage::from_fn(384, 192, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgb([(seed >> 24) as u8, (seed >> 16) as u8, (seed >> 8) as u8])
        });
        let mut bytes = Cursor::new(Vec::new());
        noise.write_to(&mut bytes, ImageFormat::WebP).unwrap();
        let data = encode(bytes.get_ref()).unwrap();
        assert!(data.len() <= MAX_DATA);
        let jpeg = decode(&data, "Renkler").unwrap();
        let thumb = image::load_from_memory(&jpeg).unwrap();
        assert_eq!(thumb.width(), 2 * thumb.height());
        assert!((192..=MAX_SIDE).contains(&thumb.width()));
    }

    #[test]
    fn rejects_unsafe_schemes_and_invalid_or_oversized_image_sources() {
        assert!(encode(b"<svg/>").is_none());
        assert!(encode(&vec![0u8; MAX_FILE as usize + 1]).is_none());
        assert!(decode("https://example.invalid/photo", "Photo").is_none());
        assert!(decode("data:image/svg+xml;base64,QWJj", "Photo").is_none());
        assert!(decode("data:image/jpeg;base64,QWJj", "Photo").is_none());
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg)
            .encode_image(&image::RgbImage::new(MAX_SIDE + 1, 2))
            .unwrap();
        assert!(decode(&format!("{PREFIX}{}", STANDARD.encode(jpeg)), "Picture").is_none());
    }
}
