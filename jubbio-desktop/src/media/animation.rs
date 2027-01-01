//! Use the same frame composition rules for streaming and in-memory decoding.
use image::{AnimationDecoder, Frames, ImageFormat, ImageResult};
use std::io::{BufRead, Seek};
#[cfg(test)]
use super::geometry::{aspect_rect, bgra, fitted};
#[cfg(test)]
use image::Frame;

#[cfg(test)]
const PIXEL_BUDGET: u64 = 16_000_000;

pub(crate) fn frames<'a>(
    reader: impl BufRead + Seek + 'a,
    format: ImageFormat,
) -> ImageResult<Option<Frames<'a>>> {
    Ok(Some(match format {
        ImageFormat::Gif => image::codecs::gif::GifDecoder::new(reader)?.into_frames(),
        ImageFormat::WebP => {
            let mut decoder = image::codecs::webp::WebPDecoder::new(reader)?;
            if !decoder.has_animation() {
                return Ok(None);
            }
            // Without a background image-webp skips disposal, leaving trails
            // behind moving emoji. Keep non-disposed patches for delta frames.
            decoder.set_background_color(image::Rgba([0, 0, 0, 0]))?;
            decoder.into_frames()
        }
        ImageFormat::Png => {
            let decoder = image::codecs::png::PngDecoder::new(reader)?;
            if !decoder.is_apng()? {
                return Ok(None);
            }
            decoder.apng()?.into_frames()
        }
        _ => return Ok(None),
    }))
}

#[cfg(test)]
pub(super) fn decode(bytes: &[u8], max_side: u32, aspect: Option<(u32, u32)>) -> Option<Vec<Frame>> {
    let frames = frames(std::io::Cursor::new(bytes), image::guess_format(bytes).ok()?).ok()??;
    fit_frames(frames, max_side, aspect, PIXEL_BUDGET)
}

#[cfg(test)]
fn fit_frames(
    frames: impl Iterator<Item = image::ImageResult<Frame>>,
    max_side: u32,
    aspect: Option<(u32, u32)>,
    budget: u64,
) -> Option<Vec<Frame>> {
    let mut output: Vec<Frame> = Vec::new();
    let mut target = None;
    for frame in frames {
        let frame = frame.ok()?;
        let delay = frame.delay();
        let buffer = frame.into_buffer();
        if buffer.width() == 0 || buffer.height() == 0 {
            return None;
        }
        let buffer = match aspect.map(|ratio| aspect_rect(buffer.width(), buffer.height(), ratio)) {
            Some((x, y, w, h)) if (w, h) != (buffer.width(), buffer.height()) => {
                image::imageops::crop_imm(&buffer, x, y, w, h).to_image()
            }
            _ => buffer,
        };
        let (mut w, mut h) = *target.get_or_insert_with(|| fitted(buffer.width(), buffer.height(), max_side));
        if w as u64 * h as u64 * (output.len() as u64 + 1) > budget && (w > 1 || h > 1) {
            let scale =
                ((budget.max(1) as f64 / (output.len() as f64 + 1.0) / (w as f64 * h as f64)).sqrt() * 0.8).min(0.8);
            w = ((w as f64 * scale).floor() as u32).max(1);
            h = ((h as f64 * scale).floor() as u32).max(1);
            for old in &mut output {
                *old = Frame::from_parts(
                    image::imageops::resize(old.buffer(), w, h, image::imageops::FilterType::Triangle),
                    0,
                    0,
                    old.delay(),
                );
            }
            target = Some((w, h));
        }
        let buffer = if buffer.dimensions() != (w, h) {
            image::imageops::resize(&buffer, w, h, image::imageops::FilterType::Triangle)
        } else {
            buffer
        };
        output.push(Frame::from_parts(bgra(buffer), 0, 0, delay));
    }
    (output.len() > 1).then_some(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    // A 6x2 canvas with three 2x2 patches. The first must stay visible.
    // Only the middle patch requests disposal before the last one appears.
    #[test]
    fn animated_webp_clears_only_the_disposed_patch() {
        fn chunk(dst: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
            dst.extend_from_slice(tag);
            dst.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            dst.extend_from_slice(payload);
            if payload.len() % 2 != 0 { dst.push(0); }
        }

        let mut body = b"WEBP".to_vec();
        chunk(&mut body, b"VP8X", &[0x12, 0, 0, 0, 5, 0, 0, 1, 0, 0]);
        chunk(&mut body, b"ANIM", &[0; 6]);
        for (offset, dispose, color) in [
            (0, 0, [255, 0, 0, 255]),
            (1, 1, [0, 255, 0, 255]),
            (2, 0, [0, 0, 255, 255]),
        ] {
            let mut encoded = Vec::new();
            image::codecs::webp::WebPEncoder::new_lossless(&mut encoded)
                .encode(&color.repeat(4), 2, 2, image::ExtendedColorType::Rgba8).unwrap();
            // ANMF uses offsets in units of two pixels and dimensions minus one.
            let mut frame = vec![offset, 0, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 40, 0, 0, 2 | dispose];
            frame.extend_from_slice(&encoded[12..]); // omit the standalone RIFF/WEBP header
            chunk(&mut body, b"ANMF", &frame);
        }
        let mut bytes = Vec::new();
        chunk(&mut bytes, b"RIFF", &body);
        let frames = decode(&bytes, 6, None).unwrap();
        assert_eq!(frames.len(), 3);
        assert!(frames.iter().all(|frame| frame.delay() == image::Delay::from_numer_denom_ms(40, 1)));
        assert_eq!(frames[1].buffer().get_pixel(2, 0).0, [0, 255, 0, 255]);
        let last = frames[2].buffer();
        assert_eq!(last.get_pixel(0, 0).0, [0, 0, 255, 255]);
        assert_eq!(last.get_pixel(2, 0).0, [0, 0, 0, 0]);
        assert_eq!(last.get_pixel(4, 0).0, [255, 0, 0, 255]);
    }

    #[test]
    fn long_animation_keeps_all_frames_and_delays_under_memory_pressure() {
        let frames = (0..360).map(|i| {
            Ok(Frame::from_parts(
                image::RgbaImage::from_pixel(16, 8, image::Rgba([i as u8, 12, 34, 255])),
                0,
                0,
                image::Delay::from_numer_denom_ms(20 + i, 1),
            ))
        });
        let output = fit_frames(frames, 32, None, 4096).unwrap();
        assert_eq!(output.len(), 360);
        assert_eq!(output[359].delay(), image::Delay::from_numer_denom_ms(379, 1));
        assert!(
            output
                .iter()
                .map(|f| f.buffer().width() as u64 * f.buffer().height() as u64)
                .sum::<u64>()
                <= 4096
        );
        assert_eq!(output[359].buffer().get_pixel(0, 0).0, [34, 12, 359u16 as u8, 255]);
    }
    #[test]
    fn banner_frames_are_cropped_to_identical_dimensions() {
        let frames = (0..3).map(|_| Ok(Frame::new(image::RgbaImage::new(40, 40))));
        let output = fit_frames(frames, 40, Some((16, 6)), 10000).unwrap();
        assert!(output.iter().all(|f| f.buffer().dimensions() == (40, 15)));
    }
    #[test]
    fn gif_without_a_gif_filename_is_detected_from_bytes() {
        let mut bytes = Vec::new();
        image::codecs::gif::GifEncoder::new(&mut bytes)
            .encode_frames((0..360).map(|_| {
                Frame::from_parts(
                    image::RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255])),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(50, 1),
                )
            }))
            .unwrap();
        let frames = decode(&bytes, 4, None).unwrap();
        assert_eq!(frames.len(), 360);
        assert_eq!(frames[0].delay(), image::Delay::from_numer_denom_ms(50, 1));
    }
}
