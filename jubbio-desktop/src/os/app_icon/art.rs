//! Draw the embedded Jubbio mark on three local tiles. The settings thumbnail,
//! window, launcher and tray all use the same render and alpha handling.
use super::Choice;
use image::{imageops, RgbaImage};
use std::sync::OnceLock;

fn classic() -> Option<RgbaImage> {
    // The 256 px PNG in the shipped ICO is already masked for the desktop.
    let ico = jubbio_ui::assets::get("jubbio.ico")?;
    let count = u16::from_le_bytes(ico.get(4..6)?.try_into().ok()?) as usize;
    let entry = ico
        .get(6..)?
        .chunks_exact(16)
        .take(count)
        .find(|e| e[0] == 0 && e[1] == 0)?;
    let length = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
    let start = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
    let png = ico.get(start..start.checked_add(length)?)?;
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    Some(image.into_rgba8())
}

fn draw(icon: Choice) -> Option<RgbaImage> {
    let (top, bottom): ([u8; 3], [u8; 3]) = match icon {
        Choice::Classic => return classic(),
        Choice::Violet => ([140, 86, 246], [66, 33, 152]),
        Choice::Ocean => ([0, 171, 182], [7, 67, 133]),
        Choice::Coral => ([252, 121, 72], [190, 26, 89]),
    };
    let svg = jubbio_ui::assets::get("icons/jubbio-logo-white.svg")?;
    let tree = resvg::usvg::Tree::from_data(svg, &Default::default()).ok()?;
    let mut mark = resvg::tiny_skia::Pixmap::new(256, 256)?;
    let scale = 180.0 / tree.size().height().max(tree.size().width());
    let dx = (256.0 - scale * tree.size().width()) / 2.0;
    let dy = (256.0 - scale * tree.size().height()) / 2.0;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_row(scale, 0., 0., scale, dx, dy),
        &mut mark.as_mut(),
    );
    let mut image = RgbaImage::new(256, 256);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let x0 = ((x as f32 - 127.5).abs() - 64.0).max(0.0);
        let y0 = ((y as f32 - 127.5).abs() - 64.0).max(0.0);
        let alpha = (64.5 - (x0 * x0 + y0 * y0).sqrt()).clamp(0.0, 1.0);
        if alpha == 0.0 {
            continue;
        }
        let t = (x + 2 * y) as f32 / 765.0;
        let fg = &mark.data()[((y * 256 + x) * 4) as usize..];
        // tiny-skia components already include the mark's opacity.
        for k in 0..3 {
            let bg = top[k] as f32 * (1.0 - t) + bottom[k] as f32 * t;
            pixel.0[k] = (fg[k] as f32 + bg * (1.0 - fg[3] as f32 / 255.0)).round() as u8;
        }
        pixel.0[3] = (alpha * 255.0).round() as u8;
    }
    Some(image)
}

pub(super) fn frame(icon: Choice, side: u32) -> Option<RgbaImage> {
    static FRAMES: [OnceLock<Option<RgbaImage>>; 4] = [const { OnceLock::new() }; 4];
    if !(1..=256).contains(&side) {
        return None;
    }
    let full = FRAMES[icon as usize].get_or_init(|| draw(icon)).as_ref()?;
    if full.dimensions() == (side, side) {
        return Some(full.clone());
    }
    Some(imageops::resize(full, side, side, imageops::FilterType::Lanczos3))
}

pub(super) fn png(icon: Choice, side: u32) -> Option<Vec<u8>> {
    let mut png = std::io::Cursor::new(Vec::new());
    frame(icon, side)?.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}
