//! Shared React participant colors and viewport-safe tile geometry.
pub fn participant_hsl(identity: &str, dark: bool) -> (f32, f32, f32) {
    // JavaScript charCodeAt/hash | 0: hash UTF-16 code units with signed i32 wrapping.
    let hash = identity.encode_utf16().fold(0i32, |hash, c| hash.wrapping_mul(31).wrapping_add(i32::from(c)));
    let n = i64::from(hash);
    ((n.abs() % 360) as f32 / 360.0, (20 + (n * 3).abs() % 20) as f32 / 100.0,
     ((if dark { 20 } else { 75 }) + (n * 5).abs() % 15) as f32 / 100.0)
}

pub fn tile_size(count: usize, viewport: (f32, f32), content: (f32, f32)) -> (f32, f32) {
    let (vw, vh) = viewport;
    let (available_w, available_h) = (content.0.max(1.0), content.1.max(1.0));
    let preferred = match count {
        0 | 1 => (0.55 * vh * 16.0 / 9.0).min(0.9 * vw),
        2 => 450f32.min(0.45 * vw),
        3 | 4 => 400f32.min(0.45 * vw),
        5 | 6 => 320f32.min(0.30 * vw),
        _ => 320f32.min(0.24 * vw),
    };
    let width = preferred.min(available_w).min(if count <= 1 { available_h * 16.0 / 9.0 } else { f32::MAX });
    (width, width * 9.0 / 16.0)
}

/// Mirror complete RGBA/BGRA pixels; preserve rows and channel order.
pub fn mirror_pixels(width: usize, pixels: &[u8]) -> Vec<u8> {
    if width == 0 { return Vec::new(); }
    let mut mirrored = Vec::with_capacity(pixels.len());
    for row in pixels.chunks_exact(width * 4) {
        for pixel in row.chunks_exact(4).rev() { mirrored.extend_from_slice(pixel); }
    }
    mirrored
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mirror_preserves_scanlines_channels_and_original_frame() {
        let pixels: Vec<u8> = (0..16).collect();
        assert_eq!(mirror_pixels(2, &pixels), vec![4,5,6,7,0,1,2,3,12,13,14,15,8,9,10,11]);
        assert_eq!(pixels, (0..16).collect::<Vec<u8>>());
    }
    #[test]
    fn narrow_rooms_and_chat_panels_cannot_overflow_a_tile() {
        for count in [1, 2, 4, 6, 12] {
            for width in [1.0, 180.0, 360.0, 900.0] {
                let (w, h) = tile_size(count, (1440.0, 900.0), (width, 200.0));
                assert!(w > 0.0 && w <= width);
                assert!((w / h - 16.0 / 9.0).abs() < 0.001);
                if count == 1 { assert!(h <= 200.001); }
            }
        }
    }
    #[test]
    fn participant_palette_matches_react_and_switches_lightness_only() {
        let dark = participant_hsl("42", true);
        let light = participant_hsl("42", false);
        // JS hash("42") = 1662: hue=222, saturation=26, lightness=20/75.
        assert_eq!(dark, (222.0 / 360.0, 0.26, 0.20));
        assert_eq!(light, (dark.0, dark.1, 0.75));
    }
}
