//! The picture of the update window, drawn in software with anti-aliasing (tiny-skia for the shapes, skrifa for Inter's
//! outlines, so the text is the app's font at the app's weights). The window shows the result with per-pixel alpha, which is
//! what gives the card its soft corners and shadow. Everything is laid out in logical pixels and scaled by the display.
use skrifa::instance::{Location, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};
use std::sync::OnceLock;
use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform};

#[path = "../../crates/jubbio-ui/src/update_card_design.rs"]
mod design;

/// The variable Inter the client embeds.
static INTER: &[u8] = include_bytes!("../../assets/fonts/inter/Inter-Variable.ttf");
static LOGO: &str = include_str!("../../assets/icons/jubbio-logo-white.svg");

/// The card and the room around it for the shadow.
pub const CARD: (f32, f32) = (design::WIDTH, 2.0 + design::PAD_TOP + design::LOGO_SIZE + design::TITLE_GAP
    + design::TITLE_LINE + design::VERSION_GAP + design::VERSION_LINE + design::ROW_GAP + design::SEGMENT_H
    + design::ROW_GAP + design::DETAIL_LINE + design::PAD_BOTTOM);
pub const MARGIN: f32 = 32.0;
pub const WINDOW: (f32, f32) = (CARD.0 + MARGIN * 2.0, CARD.1 + MARGIN * 2.0);

fn color(hex: u32, alpha: f32) -> Color {
    Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, (alpha * 255.0).round() as u8)
}

// the app's `Dark` palette
const SURFACE: u32 = 0x141416;
const TEXT: u32 = 0xfafafa;
const MUTED: u32 = 0xa1a1aa;
const DETAIL: u32 = 0xd4d4d8;
const DANGER: u32 = 0xf87171;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bar {
    /// 0‥1
    Done(f32),
    /// the length is unknown: a block slides along (`tick` counts frames)
    Sliding(u32),
}

pub struct View<'a> {
    pub title: &'a str,
    pub line: &'a str,
    pub versions: &'a str,
    pub failed: bool,
    pub bar: Bar,
}

// -----------------------------------------------------------------------------------------------------------------------
// Text
// -----------------------------------------------------------------------------------------------------------------------

struct Pen {
    path: PathBuilder,
    x: f32,
    y: f32,
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x, self.y - y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x, self.y - y);
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.path.quad_to(self.x + cx0, self.y - cy0, self.x + x, self.y - y);
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.path.cubic_to(self.x + cx0, self.y - cy0, self.x + cx1, self.y - cy1, self.x + x, self.y - y);
    }
    fn close(&mut self) {
        self.path.close();
    }
}

struct Face {
    font: FontRef<'static>,
}

fn face() -> Option<&'static Face> {
    static FACE: OnceLock<Option<Face>> = OnceLock::new();
    FACE.get_or_init(|| FontRef::new(INTER).ok().map(|font| Face { font })).as_ref()
}

/// The outline of `text` in Inter at `weight`, `size` logical pixels, centred on `centre_x` with its baseline at `baseline`.
fn text_path(text: &str, size: f32, weight: f32, centre_x: f32, baseline: f32) -> Option<(Path, f32)> {
    let face = face()?;
    let location: Location = face.font.axes().location([("wght", weight)]);
    let metrics = face.font.glyph_metrics(Size::new(size), &location);
    let charmap = face.font.charmap();
    let outlines = face.font.outline_glyphs();
    let glyphs: Vec<_> = text.chars().map(|c| charmap.map(c).unwrap_or_default()).collect();
    let width: f32 = glyphs.iter().map(|glyph| metrics.advance_width(*glyph).unwrap_or(0.0)).sum();
    let mut pen = Pen { path: PathBuilder::new(), x: centre_x - width / 2.0, y: baseline };
    for glyph in glyphs {
        if let Some(outline) = outlines.get(glyph) {
            let _ = outline.draw(DrawSettings::unhinted(Size::new(size), &location), &mut pen);
        }
        pen.x += metrics.advance_width(glyph).unwrap_or(0.0);
    }
    pen.path.finish().map(|path| (path, width))
}

fn draw_text(pixmap: &mut Pixmap, root: Transform, text: &str, size: f32, weight: f32, centre_x: f32, baseline: f32, hex: u32) {
    if let Some((path, _)) = text_path(text, size, weight, centre_x, baseline) {
        let mut paint = Paint::default();
        paint.set_color(color(hex, 1.0));
        paint.anti_alias = true;
        pixmap.fill_path(&path, &paint, FillRule::Winding, root, None);
    }
}

// -----------------------------------------------------------------------------------------------------------------------
// Shapes
// -----------------------------------------------------------------------------------------------------------------------

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = r * 0.552_284_75;
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    b.line_to(x, y + r);
    b.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    b.close();
    b.finish()
}

/// The paths of the white Jubbio logo used by the app and the gallery.
fn logo() -> &'static Vec<(Path, u32)> {
    static PATHS: OnceLock<Vec<(Path, u32)>> = OnceLock::new();
    PATHS.get_or_init(|| {
        let mut out = Vec::new();
        for element in LOGO.split('<').skip(1) {
            let attribute = |name: &str| -> Option<String> {
                let start = element.find(&format!("{name}=\""))? + name.len() + 2;
                Some(element[start..start + element[start..].find('"')?].to_owned())
            };
            let fill = attribute("fill").and_then(|value| u32::from_str_radix(value.trim_start_matches('#'), 16).ok().or(if value == "black" { Some(0) } else { None }));
            let Some(fill) = fill else { continue };
            if element.starts_with("path") {
                if let Some(data) = attribute("d") {
                    let mut builder = PathBuilder::new();
                    let mut start = (0.0, 0.0);
                    for segment in svgtypes::SimplifyingPathParser::from(data.as_str()).flatten() {
                        match segment {
                            svgtypes::SimplePathSegment::MoveTo { x, y } => {
                                builder.move_to(x as f32, y as f32);
                                start = (x, y);
                            }
                            svgtypes::SimplePathSegment::LineTo { x, y } => builder.line_to(x as f32, y as f32),
                            svgtypes::SimplePathSegment::Quadratic { x1, y1, x, y } => builder.quad_to(x1 as f32, y1 as f32, x as f32, y as f32),
                            svgtypes::SimplePathSegment::CurveTo { x1, y1, x2, y2, x, y } => builder.cubic_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32),
                            svgtypes::SimplePathSegment::ClosePath => {
                                builder.close();
                                let _ = start;
                            }
                        }
                    }
                    if let Some(path) = builder.finish() {
                        out.push((path, fill));
                    }
                }
            } else if element.starts_with("ellipse") {
                let number = |name: &str| attribute(name).and_then(|value| value.parse::<f32>().ok()).unwrap_or(0.0);
                let (cx, cy, rx, ry) = (number("cx"), number("cy"), number("rx"), number("ry"));
                if let Some(path) = PathBuilder::from_oval(Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0).unwrap_or(Rect::from_xywh(0.0, 0.0, 1.0, 1.0).unwrap())) {
                    out.push((path, fill));
                }
            }
        }
        out
    })
}

/// One frame, `scale` device pixels per logical pixel. Premultiplied RGBA; the corners and the room around the card are
/// transparent apart from the shadow.
pub fn frame(view: &View, scale: f32) -> Option<Pixmap> {
    let (w, h) = ((WINDOW.0 * scale).ceil() as u32, (WINDOW.1 * scale).ceil() as u32);
    let mut pixmap = Pixmap::new(w, h)?;
    let root = Transform::from_scale(scale, scale);
    let (cx, cy, cw, ch) = (MARGIN, MARGIN, CARD.0, CARD.1);
    let centre = cx + cw / 2.0;

    // the shadow: stacked translucent rounded rectangles, wider and fainter outwards
    for step in (0..18).rev() {
        let grow = step as f32 * 1.4;
        if let Some(path) = rounded(cx - grow, cy - grow + 10.0, cw + grow * 2.0, ch + grow * 2.0, design::RADIUS + grow) {
            let mut paint = Paint::default();
            paint.set_color(color(0x000000, 0.013));
            paint.anti_alias = true;
            pixmap.fill_path(&path, &paint, FillRule::Winding, root, None);
        }
    }

    // the card and its hairline
    if let Some(card) = rounded(cx, cy, cw, ch, design::RADIUS) {
        let mut paint = Paint::default();
        paint.set_color(color(SURFACE, 1.0));
        paint.anti_alias = true;
        pixmap.fill_path(&card, &paint, FillRule::Winding, root, None);
        if let Some(inner) = rounded(cx + 0.5, cy + 0.5, cw - 1.0, ch - 1.0, design::RADIUS - 0.5) {
            let mut line = Paint::default();
            line.set_color(color(0xffffff, design::BORDER_OPACITY));
            line.anti_alias = true;
            pixmap.stroke_path(&inner, &line, &Stroke { width: 1.0, ..Stroke::default() }, root, None);
        }
    }

    // the mark, 32×33 in the file
    let k = design::LOGO_SIZE / 33.0;
    let mark_top = cy + 1.0 + design::PAD_TOP;
    let mark_origin = (centre - 32.0 * k / 2.0, mark_top);
    let mark = root.pre_translate(mark_origin.0, mark_origin.1).pre_scale(k, k);
    for (path, fill) in logo() {
        let mut paint = Paint::default();
        paint.set_color(color(*fill, 1.0));
        paint.anti_alias = true;
        pixmap.fill_path(path, &paint, FillRule::Winding, mark, None);
    }

    let title_top = mark_top + design::LOGO_SIZE + design::TITLE_GAP;
    draw_text(&mut pixmap, root, view.title, design::TITLE_SIZE, 700.0, centre, title_top + 16.0,
        if view.failed { DANGER } else { TEXT });
    let mut bottom = title_top + design::TITLE_LINE;
    if !view.versions.is_empty() {
        let top = bottom + design::VERSION_GAP;
        draw_text(&mut pixmap, root, view.versions, design::VERSION_SIZE, 400.0, centre, top + 13.0, MUTED);
        bottom = top + design::VERSION_LINE;
    }
    if !view.failed {
        let top = bottom + design::ROW_GAP;
        let step = design::SEGMENT_W + design::SEGMENT_GAP;
        let width = design::SEGMENTS as f32 * step - design::SEGMENT_GAP;
        debug_assert!(width <= cw - 2.0 * design::PAD_X);
        let (progress, phase) = match view.bar {
            Bar::Done(fraction) => (Some(fraction), 0.0),
            Bar::Sliding(tick) => (None, (tick as f32 * 0.016 / design::SWEEP_SECONDS).fract()),
        };
        for index in 0..design::SEGMENTS {
            let x = centre - width / 2.0 + index as f32 * step;
            let rect = Rect::from_xywh(x, top, design::SEGMENT_W, design::SEGMENT_H).unwrap();
            let mut paint = Paint::default();
            paint.set_color(color(design::PROGRESS_BLUE, design::segment_opacity(index, design::SEGMENTS, progress, phase)));
            paint.anti_alias = true;
            pixmap.fill_rect(rect, &paint, root, None);
        }
        bottom = top + design::SEGMENT_H;
    }
    draw_text(&mut pixmap, root, view.line, design::DETAIL_SIZE, 400.0, centre,
        bottom + design::ROW_GAP + 14.0, DETAIL);
    Some(pixmap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_font_the_logo_and_the_card_all_draw() {
        assert!(face().is_some());
        assert!(logo().len() >= 8);
        let view = View { title: "Jubbio güncelleniyor", line: "Yeni sürüm yükleniyor…", versions: "0.1.0 → 0.2.0", failed: false, bar: Bar::Done(0.5) };
        let pixmap = frame(&view, 1.0).unwrap();
        assert_eq!((pixmap.width(), pixmap.height()), (WINDOW.0 as u32, WINDOW.1 as u32));
        // the corner outside the card is empty, the middle of it is solid
        assert_eq!(pixmap.pixel(1, 1).unwrap().alpha(), 0);
        assert_eq!(pixmap.pixel(WINDOW.0 as u32 / 2, MARGIN as u32 + 20).unwrap().alpha(), 255);
        // the Turkish letters have glyphs
        let (_, width) = text_path("ığüşöçİĞÜŞÖÇ", 14.0, 400.0, 0.0, 0.0).unwrap();
        assert!(width > 60.0);
    }
}
