//! Screen and PNG share the same ordered shapes, text wrapping and emoji cells.
//! Only the screen renderer adds dots, in-progress objects and the selection.
use super::*;
use gpui::{point, size, App, Bounds, PathBuilder, Pixels, RenderImage, TextRun};
use std::{collections::HashMap, sync::Arc};

pub(super) type XY = (f32, f32);
pub(super) const INTER: &[u8] = include_bytes!("../../assets/fonts/inter/static/Inter-Medium.ttf");

pub(super) fn family(font: &str) -> &'static str {
    match font {
        "serif" => "Georgia",
        "mono" => "Consolas",
        "hand" => "Comic Sans MS",
        _ => "Inter",
    }
}
pub(super) fn is_emoji(item: &Item) -> bool {
    item.kind == Kind::Text && crate::chat::emoji_picker::sprites::find_native(&item.text).is_some()
}
pub(super) fn emoji_image(o: &Item, cx: &mut App) -> Option<Arc<RenderImage>> {
    if !is_emoji(o) {
        return None;
    }
    crate::chat::emoji_picker::sprites::sprite_image(&o.text, true, cx)
}
pub(super) fn faces(name: &str) -> &'static [ttf_parser::Face<'static>] {
    type Faces = std::sync::OnceLock<Vec<ttf_parser::Face<'static>>>;
    static SANS: Faces = Faces::new();
    static SERIF: Faces = Faces::new();
    static HAND: Faces = Faces::new();
    static MONO: Faces = Faces::new();
    let cache = match name {
        "serif" => &SERIF,
        "hand" => &HAND,
        "mono" => &MONO,
        _ => &SANS,
    };
    cache.get_or_init(|| {
        macro_rules! pair {
            ($font:literal) => {
                [
                    include_bytes!(concat!("../../assets/fonts/name-styles/", $font, "-latin.ttf")).as_slice(),
                    include_bytes!(concat!(
                        "../../assets/fonts/name-styles/",
                        $font,
                        "-latin-ext.ttf"
                    ))
                    .as_slice(),
                ]
            };
        }
        let mut data: Vec<&'static [u8]> = match name {
            "hand" => pair!("comic").to_vec(),
            "serif" => pair!("serif").to_vec(),
            "mono" => pair!("typewriter").to_vec(),
            _ => vec![],
        };
        data.push(INTER);
        data.into_iter()
            .filter_map(|bytes| ttf_parser::Face::parse(bytes, 0).ok())
            .collect()
    })
}

pub(super) fn inline_emoji(cluster: &str) -> bool {
    !cluster.is_ascii() && crate::chat::emoji_picker::sprites::find_native(cluster).is_some()
}

pub(super) fn rows(o: &Item) -> Vec<String> {
    use unicode_segmentation::UnicodeSegmentation;
    if is_emoji(o) {
        return vec![o.text.clone()];
    }
    let fonts = faces(&o.font);
    let width = (o.w - if o.kind == Kind::Note { 28 } else { 2 }).max(1) as f32;
    let advance = |cluster: &str| {
        if inline_emoji(cluster) {
            return o.size as f32;
        }
        cluster
            .chars()
            .map(|c| {
                let ratio = fonts
                    .iter()
                    .find_map(|f| Some(f.glyph_hor_advance(f.glyph_index(c)?)? as f32 / f.units_per_em() as f32))
                    .unwrap_or(0.58);
                ratio * o.size as f32
            })
            .sum::<f32>()
    };
    let mut lines = Vec::new();
    for paragraph in o.text.split('\n') {
        let mut line = String::new();
        let mut used = 0.;
        for word in paragraph.split_inclusive(char::is_whitespace) {
            let word_width: f32 = word.trim_end().graphemes(true).map(advance).sum();
            if used + word_width > width && !line.is_empty() {
                lines.push(line.trim_end().to_string());
                line.clear();
                used = 0.;
            }
            // Wrapping must never split a skin modifier, ZWJ emoji or a
            // decomposed character across two rows.
            for cluster in word.graphemes(true) {
                let w = advance(cluster);
                if !cluster.trim().is_empty() && used + w > width && !line.is_empty() {
                    lines.push(std::mem::take(&mut line));
                    used = 0.;
                }
                line.push_str(cluster);
                used += w;
            }
        }
        lines.push(line);
    }
    lines
}
pub(super) fn fit_text(o: &mut Item) {
    if !o.kind.text() {
        return;
    }
    let h = (rows(o).len() as f32 * o.size as f32 * 1.3).ceil() as i32;
    o.h = if o.kind == Kind::Note { o.h.max(h + 32) } else { h + 6 }.min(8000);
}

#[derive(Clone, Copy)]
pub(super) enum Segment {
    Start(XY),
    Line(XY),
    Cubic(XY, XY, XY),
    Close,
}

pub(super) fn shape(o: &Item) -> Vec<Segment> {
    use Segment::*;
    let (x, y, w, h) = (o.x as f32, o.y as f32, o.w as f32, o.h as f32);
    let p = |a: f32, b: f32| (x + a * w / 100., y + b * h / 100.);
    let polygon = |points: &[XY]| {
        let mut path = vec![Start(p(points[0].0, points[0].1))];
        path.extend(points.iter().skip(1).map(|&(a, b)| Line(p(a, b))));
        path.push(Close);
        path
    };
    match o.kind {
        Kind::Triangle => polygon(&[(50., 1.), (99., 99.), (1., 99.)]),
        Kind::Diamond => polygon(&[(50., 0.), (100., 50.), (50., 100.), (0., 50.)]),
        Kind::Star => polygon(&[
            (50., 0.),
            (62., 35.),
            (100., 37.),
            (70., 59.),
            (79., 97.),
            (50., 75.),
            (21., 97.),
            (30., 59.),
            (0., 37.),
            (38., 35.),
        ]),
        Kind::Heart => vec![
            Start(p(50., 98.)),
            Cubic(p(41., 85.), p(0., 60.), p(0., 30.)),
            Cubic(p(0., 1.), p(32., -9.), p(50., 16.)),
            Cubic(p(68., -9.), p(100., 1.), p(100., 30.)),
            Cubic(p(100., 60.), p(59., 85.), p(50., 98.)),
            Close,
        ],
        Kind::Ellipse => vec![
            Start(p(50., 0.)),
            Cubic(p(77.614, 0.), p(100., 22.386), p(100., 50.)),
            Cubic(p(100., 77.614), p(77.614, 100.), p(50., 100.)),
            Cubic(p(22.386, 100.), p(0., 77.614), p(0., 50.)),
            Cubic(p(0., 22.386), p(22.386, 0.), p(50., 0.)),
            Close,
        ],
        Kind::Rect | Kind::Note => {
            let r = 6f32.min(w / 5.).min(h / 5.);
            vec![
                Start((x + r, y)),
                Line((x + w - r, y)),
                Cubic((x + w, y), (x + w, y), (x + w, y + r)),
                Line((x + w, y + h - r)),
                Cubic((x + w, y + h), (x + w, y + h), (x + w - r, y + h)),
                Line((x + r, y + h)),
                Cubic((x, y + h), (x, y + h), (x, y + h - r)),
                Line((x, y + r)),
                Cubic((x, y), (x, y), (x + r, y)),
                Close,
            ]
        }
        _ if o.kind.path() => {
            let mut points = path_points(o);
            let Some(first) = points.next() else { return vec![] };
            let mut last = first;
            let mut path = vec![Start(first)];
            for pt in points {
                path.push(Line(pt));
                last = pt;
            }
            if o.kind == Kind::Arrow {
                let angle = (last.1 - first.1).atan2(last.0 - first.0);
                let (s, c) = angle.sin_cos();
                let tip = |dy: f32| {
                    (
                        last.0 + (-3. * c - dy * s) * o.size as f32,
                        last.1 + (-3. * s + dy * c) * o.size as f32,
                    )
                };
                path.extend([Start(tip(-2.)), Line(last), Line(tip(2.))]);
            }
            path
        }
        _ => vec![],
    }
}

pub(super) fn item_rect(o: &Item) -> (f32, f32, f32, f32) {
    let (x, y, w, h) = (o.x as f32, o.y as f32, o.w as f32, o.h as f32);
    if is_emoji(o) {
        let side = w.min(h).min(o.size as f32 * 1.25);
        (x + (w - side) / 2., y + (h - side) / 2., side, side)
    } else {
        (x, y, w, h)
    }
}

pub(super) struct Frame {
    camera: Camera,
    items: Vec<Item>,
    textures: HashMap<String, (Arc<RenderImage>, usize)>,
    selected: Option<Rect>,
    marquee: Option<Rect>,
    can_write: bool,
}
impl Frame {
    pub fn new(p: &Panel, cx: &mut App) -> Self {
        let items = p.displayed();
        let mut textures = HashMap::new();
        for o in &items {
            let image = if o.kind == Kind::Image {
                p.images.texture(&o.asset, o.v == 0)
            } else {
                emoji_image(o, cx).map(|img| (img, 0))
            };
            if let Some(texture) = image {
                textures.insert(o.id.clone(), texture);
            }
        }
        let selected = if p.typing.is_none() && p.gesture.is_none() && !p.selected.is_empty() {
            Rect::bounds(
                &items
                    .iter()
                    .filter(|o| p.selected.contains(&o.id))
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        } else {
            None
        };
        Self {
            camera: p.camera,
            items,
            textures,
            selected,
            marquee: p.gesture.as_ref().and_then(|g| g.marquee),
            can_write: p.data.as_ref().is_some_and(|b| b.access.write),
        }
    }

    pub fn paint(self, view: Viewport, window: &mut Window, cx: &mut App) {
        let s = view.scale(self.camera);
        let (ox, oy) = (
            view.left + view.width / 2. - self.camera.x * s,
            view.top + view.height / 2. - self.camera.y * s,
        );
        let project = |(x, y): XY| point(px(ox + x * s), px(oy + y * s));
        let rect = |x: f32, y: f32, w: f32, h: f32| Bounds::new(project((x, y)), size(px(w * s), px(h * s)));
        let spacing = (24. * s).max(10.);
        let mut y = (oy - view.top).rem_euclid(spacing);
        while y < view.height {
            let mut x = (ox - view.left).rem_euclid(spacing);
            while x < view.width {
                window.paint_quad(
                    gpui::fill(
                        Bounds::new(
                            point(px(view.left + x - 1.), px(view.top + y - 1.)),
                            size(px(2.), px(2.)),
                        ),
                        rgb(0xd6d6e0),
                    )
                    .corner_radii(px(1.)),
                );
                x += spacing;
            }
            y += spacing;
        }
        for o in &self.items {
            let (x, y, w, h) = item_rect(o);
            let area = rect(x, y, w, h);
            let pad = o.size.clamp(0, 120) as f32 * 4. * s;
            if f32::from(area.right()) < view.left - pad
                || f32::from(area.bottom()) < view.top - pad
                || f32::from(area.origin.x) > view.left + view.width + pad
                || f32::from(area.origin.y) > view.top + view.height + pad
            {
                continue;
            }
            if let Some((image, frame)) = self.textures.get(&o.id) {
                let _ = window.paint_image(area, Default::default(), image.clone(), *frame, false);
                if image.frame_count() > 1 {
                    window.request_animation_frame();
                }
                continue;
            }
            let ink = rgb(color(&o.color).unwrap_or(PALETTE[0]));
            if o.kind == Kind::Image {
                window.paint_quad(gpui::fill(area, rgb(0xe0e1e7)).corner_radii(px(8.)));
            } else if o.kind.text() {
                let paper = o.kind == Kind::Note;
                let pad = if paper { 14. } else { 0. };
                if paper {
                    window.paint_quad(
                        gpui::fill(rect(x, y + 3., w, h), alpha(rgb(0x191a28), 0.1)).corner_radii(px(6. * s)),
                    );
                    window.paint_quad(gpui::fill(area, ink).corner_radii(px(6. * s)));
                    let mut corner = PathBuilder::fill();
                    corner.move_to(project((x + w, y + h - 16.)));
                    corner.line_to(project((x + w, y + h)));
                    corner.line_to(project((x + w - 16., y + h)));
                    corner.close();
                    if let Ok(path) = corner.build() {
                        window.paint_path(path, alpha(rgb(0), 0.1));
                    }
                }
                let font_size = o.size as f32 * s;
                if font_size < 0.7 {
                    continue;
                }
                for (i, row) in rows(o).into_iter().enumerate() {
                    if row.is_empty() {
                        continue;
                    }
                    let origin = project((x + pad, y + pad + i as f32 * o.size as f32 * 1.3));
                    if f32::from(origin.y) > view.top + view.height {
                        break;
                    }
                    if f32::from(origin.y) + font_size * 1.5 < view.top {
                        continue;
                    }
                    let run = TextRun {
                        len: row.len(),
                        font: if o.font == "sans" {
                            crate::theme::inter(FontWeight::MEDIUM)
                        } else {
                            gpui::font(family(&o.font))
                        },
                        color: if paper { rgb(0x24222a) } else { ink }.into(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let line = window.text_system().shape_line(row.into(), px(font_size), &[run], None);
                    let _ = line.paint(origin, px(font_size * 1.3), window, cx);
                }
            } else {
                let width = (o.size as f32 * s).max(0.35);
                let ink = if o.kind == Kind::Marker { alpha(ink, 0.36) } else { ink };
                if o.kind.path() && o.points.len() == 1 {
                    if let Some(pt) = path_points(o).next() {
                        dot(window, project(pt), width, ink);
                    }
                    continue;
                }
                let shape = shape(o);
                if o.filled && !o.kind.path() {
                    paint_path(window, &shape, &project, None, ink);
                }
                paint_path(window, &shape, &project, Some(width), ink);
                if o.kind.path() && o.kind != Kind::Marker {
                    if let Some(pt) = path_points(o).next() {
                        dot(window, project(pt), width, ink);
                    }
                    if let Some(pt) = path_points(o).last() {
                        dot(window, project(pt), width, ink);
                    }
                }
            }
        }
        let blue = rgb(0x4969ed);
        if let Some(a) = self.selected {
            let margin = 3. / s;
            let area = rect(
                a.x as f32 - margin,
                a.y as f32 - margin,
                a.w as f32 + 2. * margin,
                a.h as f32 + 2. * margin,
            );
            window.paint_quad(
                gpui::outline(area, blue, Default::default())
                    .border_widths(px(1.6))
                    .corner_radii(px(4.)),
            );
            if self.can_write {
                let handle = rect(
                    (a.x + a.w) as f32 - 4. / s,
                    (a.y + a.h) as f32 - 4. / s,
                    12. / s,
                    12. / s,
                );
                window.paint_quad(gpui::quad(
                    handle,
                    px(3.),
                    rgb(0xffffff),
                    px(2.),
                    blue,
                    Default::default(),
                ));
            }
        }
        if let Some(a) = self.marquee {
            window.paint_quad(gpui::quad(
                rect(a.x as f32, a.y as f32, a.w as f32, a.h as f32),
                px(0.),
                alpha(blue, 0.10),
                px(1.),
                blue,
                Default::default(),
            ));
        }
    }
}

fn dot(window: &mut Window, pt: gpui::Point<Pixels>, width: f32, ink: gpui::Rgba) {
    let radius = px(width / 2.);
    let area = Bounds::new(point(pt.x - radius, pt.y - radius), size(px(width), px(width)));
    window.paint_quad(gpui::fill(area, ink).corner_radii(radius));
}
pub(super) fn paint_path(
    window: &mut Window,
    path: &[Segment],
    project: &impl Fn(XY) -> gpui::Point<Pixels>,
    width: Option<f32>,
    ink: gpui::Rgba,
) {
    let mut builder = if let Some(width) = width {
        PathBuilder::stroke(px(width))
    } else {
        PathBuilder::fill()
    };
    for &seg in path {
        match seg {
            Segment::Start(p) => builder.move_to(project(p)),
            Segment::Line(p) => builder.line_to(project(p)),
            Segment::Cubic(a, b, p) => builder.cubic_bezier_to(project(p), project(a), project(b)),
            Segment::Close => builder.close(),
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, ink);
    }
}
