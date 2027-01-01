/// GPUI uploads BGRA textures.
pub(super) fn bgra(mut buffer: image::RgbaImage) -> image::RgbaImage {
    // Fixed-size RGBA pixels avoid two dynamic index checks on every
    // channel swap, including in an unoptimized gallery build.
    for [red, _, blue, _] in buffer.as_chunks_mut::<4>().0 {
        std::mem::swap(red, blue);
    }
    buffer
}

#[test]
fn bgra_swaps_only_red_and_blue_in_each_pixel() {
    let data = vec![255, 1, 2, 0, 3, 4, 5, 128, 6, 7, 8, 255];
    let image = image::RgbaImage::from_raw(1, 3, data).unwrap();
    assert_eq!(bgra(image).into_raw(), [2, 1, 255, 0, 5, 4, 3, 128, 8, 7, 6, 255]);
}

pub(crate) fn aspect_rect(width: u32, height: u32, (aw, ah): (u32, u32)) -> (u32, u32, u32, u32) {
    let (aw, ah) = (aw.max(1) as u64, ah.max(1) as u64);
    let (w, h) = if width as u64 * ah > height as u64 * aw {
        ((height as u64 * aw / ah).max(1) as u32, height)
    } else {
        (width, (width as u64 * ah / aw).max(1) as u32)
    };
    ((width - w) / 2, (height - h) / 2, w, h)
}

pub(super) fn fitted(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    if width <= max_side && height <= max_side {
        return (width.max(1), height.max(1));
    }
    let scale = max_side.max(1) as f32 / width.max(height).max(1) as f32;
    (
        ((width as f32 * scale).round() as u32).max(1),
        ((height as f32 * scale).round() as u32).max(1),
    )
}
