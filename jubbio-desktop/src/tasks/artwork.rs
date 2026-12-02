//! Small CSS-style artwork is rasterized once per translated label, never every frame.
use super::*;
use std::{cell::RefCell, collections::VecDeque, sync::Arc};

/// Original React CSS exported at 4x, including browser-rendered Inter and perspective.
/// Keep the renderer below for future packages with durations absent from the exported catalog.
pub(super) fn pass_png(days: i64, featured: bool) -> Option<SharedString> {
    matches!(days, 3 | 7 | 30).then(|| {
        SharedString::from(format!(
            "tasks/pass-{}{days}-{}.png",
            if featured { "featured-" } else { "" },
            crate::i18n::language()
        ))
    })
}

thread_local! {
    static PASSES: RefCell<VecDeque<(String, Arc<gpui::RenderImage>)>> = const { RefCell::new(VecDeque::new()) };
    static FONT: Arc<resvg::usvg::fontdb::Database> = {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_font_data(include_bytes!("../../assets/fonts/inter/Inter-Variable.ttf").to_vec());
        Arc::new(db)
    };
    static BADGE: Option<resvg::tiny_skia::Pixmap> = {
        let mut pixels = image::load_from_memory(include_bytes!("../../assets/icons/nexus.png")).ok()
            .map(|image| image.resize_exact(72, 72, image::imageops::FilterType::Lanczos3).into_rgba8());
        pixels.take().and_then(|mut pixels| {
            for pixel in pixels.pixels_mut() {
                let alpha = pixel.0[3] as u32;
                for channel in &mut pixel.0[..3] { *channel = ((*channel as u32 * alpha + 127) / 255) as u8; }
            }
            resvg::tiny_skia::Pixmap::from_vec(pixels.into_raw(), resvg::tiny_skia::IntSize::from_wh(72, 72)?)
        })
    };
}

fn draw_badge(pixmap: &mut resvg::tiny_skia::Pixmap) {
    BADGE.with(|badge| {
        if let Some(badge) = badge {
            let transform = resvg::tiny_skia::Transform::from_scale(1.0 / 3.0, 1.0 / 3.0)
                .post_translate(115.0 - 72.5, 26.0 - 41.5)
                .post_scale(0.97, 1.0)
                .post_rotate(-12.0)
                .post_translate(105.0, 64.0)
                .post_scale(3.0, 3.0);
            pixmap.draw_pixmap(
                0,
                0,
                badge.as_ref(),
                &resvg::tiny_skia::PixmapPaint {
                    quality: resvg::tiny_skia::FilterQuality::Bicubic,
                    ..Default::default()
                },
                transform,
                None,
            );
        }
    });
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(super) fn pass(days: i64) -> Option<Arc<gpui::RenderImage>> {
    let label = crate::i18n::format("tasks.passDays", &[("days", &days.to_string())]);
    let key = format!("{days}:{label}");
    PASSES.with(|cache| {
        if let Some((_, image)) = cache.borrow().iter().find(|(cached, _)| cached == &key) { return Some(image.clone()); }
        let (top, bottom, edge, ink) = pass_colors(tier(days));
        let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="210" height="132" viewBox="0 0 210 132">
          <defs><linearGradient id="pass" x2="1" y2="1"><stop stop-color="#{top:06x}"/><stop offset="1" stop-color="#{bottom:06x}"/></linearGradient></defs>
          <g transform="translate(105 64) rotate(-12) scale(.97 1) translate(-72.5 -41.5)">
            <rect y="5" width="145" height="83" rx="12" fill="#{edge:06x}"/>
            <rect x=".5" y=".5" width="144" height="82" rx="12" fill="url(#pass)" stroke="#{edge:06x}"/>
            <path d="M111 11V72" stroke="#{ink:06x}" stroke-opacity=".25" stroke-dasharray="3 3"/>
            <text x="14" y="26" fill="#{ink:06x}" font-family="Inter" font-weight="700" font-size="10" letter-spacing=".8">NEXUS</text>
            <text x="14" y="62" fill="#{ink:06x}" font-family="Inter" font-weight="650" font-size="20">{}</text>
          </g></svg>"##, escape(&label));
        let mut options = resvg::usvg::Options::default();
        options.fontdb = FONT.with(Clone::clone);
        let tree = resvg::usvg::Tree::from_str(&svg, &options).ok()?;
        let mut pixmap = resvg::tiny_skia::Pixmap::new(630, 396)?;
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(3.0, 3.0), &mut pixmap.as_mut());
        // This project's SVG renderer omits raster-image support. Composite the original badge
        // explicitly, preserving its colors and the pass's perspective/rotation.
        draw_badge(&mut pixmap);
        let mut pixels = pixmap.take();
        // GPUI RenderImage consumes straight BGRA, tiny-skia produces premultiplied RGBA.
        for pixel in pixels.chunks_exact_mut(4) {
            let alpha = pixel[3] as u32;
            if alpha > 0 {
                for channel in &mut pixel[..3] { *channel = ((*channel as u32 * 255 + alpha / 2) / alpha).min(255) as u8; }
            }
            pixel.swap(0, 2);
        }
        let buffer = image::RgbaImage::from_raw(630, 396, pixels)?;
        let image = Arc::new(gpui::RenderImage::new([image::Frame::new(buffer)]));
        let mut cache = cache.borrow_mut();
        if cache.len() >= 12 { cache.pop_front(); }
        cache.push_back((key, image.clone()));
        Some(image)
    })
}
