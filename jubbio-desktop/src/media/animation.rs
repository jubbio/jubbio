//! Decode every frame, preserving timings. Fit during decoding instead of buffering full-size
//! source frames or discarding long animations. Working-set pressure reduces texture resolution.
use super::geometry::{aspect_rect, bgra, fitted};
use image::{AnimationDecoder, Frame};

const PIXEL_BUDGET: u64 = 16_000_000;

pub(super) fn decode(bytes: &[u8], max_side: u32, aspect: Option<(u32, u32)>) -> Option<Vec<Frame>> {
    let cursor = std::io::Cursor::new(bytes);
    let frames = match image::guess_format(bytes).ok()? {
        image::ImageFormat::Gif => image::codecs::gif::GifDecoder::new(cursor).ok()?.into_frames(),
        image::ImageFormat::WebP => {
            let decoder = image::codecs::webp::WebPDecoder::new(cursor).ok()?;
            if !decoder.has_animation() {
                return None;
            }
            decoder.into_frames()
        }
        image::ImageFormat::Png => {
            let decoder = image::codecs::png::PngDecoder::new(cursor).ok()?;
            if !decoder.is_apng().ok()? {
                return None;
            }
            decoder.apng().ok()?.into_frames()
        }
        _ => return None,
    };
    fit_frames(frames, max_side, aspect, PIXEL_BUDGET)
}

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
