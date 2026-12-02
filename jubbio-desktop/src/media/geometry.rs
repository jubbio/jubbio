/// GPUI uploads BGRA textures.
pub(super) fn bgra(mut buffer: image::RgbaImage) -> image::RgbaImage {
    for pixel in buffer.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    buffer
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
