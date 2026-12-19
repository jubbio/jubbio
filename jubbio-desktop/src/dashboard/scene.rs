//! WeatherScene.tsx in card coordinates. Cache the stationary SVG layers and
//! paint the moving sky between them without decoding an SVG on each frame.
use super::*;
use gpui::{point, size, Bounds, PathBuilder, Pixels, RenderImage};
use std::{cell::RefCell, collections::VecDeque, sync::Arc, time::Instant};

#[derive(Clone, Copy)]
struct View {
    scale: f32,
    left: f32,
    top: f32,
    width: f32,
}

impl View {
    fn new(w: f32, h: f32, lift: f32) -> Self {
        let visible = h - lift.clamp(0., h * 0.65);
        let scale = (visible * 0.66 / 240.).clamp(0.6, 1.35);
        Self {
            scale,
            left: 200. - w / scale / 2.,
            top: 240. - visible / scale,
            width: w / scale,
        }
    }
}

fn warmth(hour: f32) -> f32 {
    (1. - (hour - 6.5).abs() / 1.4)
        .max(1. - (hour - 18.5).abs() / 1.6)
        .max(0.)
}

fn orbit(hour: f32) -> (f32, f32) {
    let t = (hour - 6.).rem_euclid(12.) / 12.;
    (100. + 240. * t, 148. - 106. * (t * std::f32::consts::PI).sin())
}

fn colors(condition: &str, day: bool, hour: Option<f32>) -> (Rgba, Rgba) {
    if let Some(time) = hour {
        return art::sky(time);
    }
    let (top, bottom) = match (condition, day) {
        ("clear", true) => (0x5b98e2, 0x9acef9),
        ("clear", false) => (0x111d42, 0x3a4d8c),
        ("partly", true) => (0x5f9fd8, 0xb3d3ee),
        ("partly", false) => (0x1b2850, 0x4b5b88),
        ("cloudy", true) => (0x70819a, 0xa9b6c6),
        ("cloudy", false) => (0x2f3748, 0x596479),
        ("fog", true) => (0x8b97a3, 0xc3cad1),
        ("fog", false) => (0x3f464e, 0x6c747c),
        ("snow", true) => (0x7399b9, 0xcadcea),
        ("snow", false) => (0x2f4560, 0x6381a0),
        ("freezing", true) => (0x5f84a3, 0xb5cde0),
        ("freezing", false) => (0x2a3d52, 0x566f88),
        ("storm", true) => (0x272a45, 0x565b84),
        ("storm", false) => (0x14162a, 0x383c5e),
        (_, true) => (0x3f6489, 0x7b98b5),
        (_, false) => (0x1f2f46, 0x3d5272),
    };

    (gpui::rgb(top), gpui::rgb(bottom))
}

fn hex(c: Rgba) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (c.r * 255.).round() as u8,
        (c.g * 255.).round() as u8,
        (c.b * 255.).round() as u8
    )
}

fn raster(svg: String, width: u32, height: u32) -> Option<Arc<RenderImage>> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).ok()?;
    let mut bitmap = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut bitmap.as_mut());
    // tiny-skia returns premultiplied RGBA, GPUI expects straight BGRA.
    let mut bytes = bitmap.take();
    for p in bytes.chunks_exact_mut(4) {
        let a = p[3] as u16;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u16 * 255 + a / 2) / a) as u8;
            }
        }
        p.swap(0, 2);
    }
    let pixels = image::RgbaImage::from_raw(width, height, bytes)?;
    Some(Arc::new(RenderImage::new([image::Frame::new(pixels)])))
}

#[derive(Clone, PartialEq)]
struct Key {
    condition: String,
    day: bool,
    hour: Option<f32>,
    lift: f32,
    width: u32,
    height: u32,
    dpi: f32,
}

struct Layers {
    sky: Arc<RenderImage>,
    land: Arc<RenderImage>,
    backdrop: Option<Arc<RenderImage>>,
    view: View,
}

impl Key {
    // Emulate the CSS backdrop-filter on the picker and forecast dock. Only sample the strip
    // behind the field, once per landscape, including its surrounding pixels.
    fn backdrop(&self, sky: &RenderImage, land: &RenderImage) -> Option<Arc<RenderImage>> {
        if self.hour.is_some() {
            return None;
        }
        let (bg, fg) = (sky.as_bytes(0)?, land.as_bytes(0)?);
        let w = (self.width as f32 / self.dpi).floor() as u32;
        if w <= 44 {
            return None;
        }
        let dock = self.lift > 0.;
        let panel_h = if dock { self.lift + 8. } else { 42. };
        let panel_w = (w as f32 - 40.).min(if !dock {
            f32::MAX
        } else if self.height as f32 / self.dpi >= 450. && w >= 480 {
            760.
        } else {
            520.
        });
        let rows = (panel_h / 3.).ceil() as u32;
        let source = image::RgbaImage::from_fn(w / 3, rows + 16, |x, y| {
            let col = ((3 * x) as f32 * self.dpi) as usize;
            let row = self
                .height
                .saturating_sub((((rows + 16 - y) * 3) as f32 * self.dpi) as u32)
                .min(self.height - 1);
            let offset = (row as usize * self.width as usize + col) * 4;
            let alpha = fg[offset + 3] as u32;
            let mix = |i: usize| ((fg[offset + i] as u32 * alpha + bg[offset + i] as u32 * (255 - alpha)) / 255) as u8;
            image::Rgba([mix(0), mix(1), mix(2), 255])
        });
        let blurred = image::imageops::blur(&source, if dock { 10. / 3. } else { 4. });
        let field = image::imageops::crop_imm(
            &blurred,
            ((w as f32 - panel_w) / 6.) as u32,
            11,
            (panel_w / 3.) as u32,
            rows,
        )
        .to_image();
        Some(Arc::new(RenderImage::new([image::Frame::new(field)])))
    }

    fn render(&self) -> Option<Layers> {
        let (w, h) = (self.width as f32 / self.dpi, self.height as f32 / self.dpi);
        let view = View::new(w, h, self.lift);
        let (from, to) = colors(&self.condition, self.day, self.hour);
        // CSS gradient endpoints are perpendicular projections of opposite corners.
        let angle = if self.hour.is_some() { 10_f32 } else { 20_f32 }.to_radians();
        let (sin, cos) = angle.sin_cos();
        let distance = (w * sin + h * cos) * 0.5;
        let (x, y) = (distance * sin, distance * cos);
        let root = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" "#,
            self.width, self.height
        );
        let sky = raster(
            format!(
                r##"{root}viewBox="0 0 {w} {h}"><defs>
            <linearGradient id="sky" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}">
            <stop stop-color="{}"/><stop offset="1" stop-color="{}"/></linearGradient>
            </defs><rect width="{w}" height="{h}" fill="url(#sky)"/></svg>"##,
                w / 2. - x,
                h / 2. - y,
                w / 2. + x,
                h / 2. + y,
                hex(from),
                hex(to)
            ),
            self.width,
            self.height,
        )?;
        let path = format!(
            "dashboard/scene-{}-{}.svg",
            self.condition,
            if self.day { "day" } else { "night" }
        );
        let src = std::str::from_utf8(crate::embedded_asset(&path)?).ok()?;
        let doc = resvg::usvg::roxmltree::Document::parse(src).ok()?;
        let mut svg = format!(
            r#"{root}viewBox="{} {} {} {}">"#,
            view.left,
            view.top,
            view.width,
            h / view.scale
        );
        let mut ground = false;
        for node in doc.root_element().children().filter(|n| n.is_element()) {
            let raw = &src[node.range()];
            if node.attribute("transform") == Some("translate(0 0)") {
                ground = true;
                let mut tile = raw.to_owned();
                for firefly in node.descendants().filter(|n| n.attribute("class") == Some("wxTwinkle")) {
                    tile = tile.replace(&src[firefly.range()], "");
                }
                // Reflect odd tiles exactly as in the web view. Adjacent slopes
                // and the trees crossing either edge now meet at the same point.
                let first = (view.left / 400.).floor() as i32;
                let last = ((view.left + view.width) / 400.).floor() as i32;
                for k in first..=last {
                    let flip = k % 2 != 0;
                    let tx = if flip { (k + 1) * 400 } else { k * 400 };
                    let sx = if flip { -1 } else { 1 };
                    svg.push_str(&format!(r#"<g transform="translate({tx} 0) scale({sx} 1)">{tile}</g>"#));
                }
            } else if node.attribute("y") == Some("110") {
                svg.push_str(&format!(
                    r#"<rect x="{}" y="110" width="{}" height="80" fill="{}"/>"#,
                    view.left,
                    view.width,
                    node.attribute("fill")?
                ));
            } else if raw.contains("wxSpinFast") {
                // Masts and hubs are stationary. The blades rotate separately.
                let mut masts = raw.to_owned();
                for rotor in node
                    .descendants()
                    .filter(|n| n.attribute("class") == Some("wxSpinFast"))
                {
                    masts = masts.replace(&src[rotor.range()], "");
                }
                for tile in (view.left / 400.).floor() as i32..=((view.left + view.width) / 400.).floor() as i32 {
                    svg.push_str(&format!(r#"<g transform="translate({} 0)">{masts}</g>"#, tile * 400));
                }
            } else if raw.contains("wxFlicker") {
                let mut tent = raw.to_owned();
                for child in node.descendants().filter(|n| n.has_attribute("class")) {
                    tent = tent.replace(&src[child.range()], "");
                }
                svg.push_str(&tent);
            } else if node.has_tag_name("defs") || (ground && !raw.contains("wxSlide") && !raw.contains("wxRipple")) {
                svg.push_str(raw);
            }
        }
        // The exported terrain stops at y=700. A raised scene can expose
        // more than 700 units, including the pixels sampled by backdrop blur.
        let bottom = view.top + h / view.scale;
        if bottom > 270. {
            let front = doc
                .descendants()
                .find(|node| node.attribute("d").is_some_and(|d| d.starts_with("M0 242")))?
                .attribute("fill")?;
            svg.push_str(&format!(
                r#"<rect x="{}" y="270" width="{}" height="{}" fill="{front}"/>"#,
                view.left - 1.,
                view.width + 2.,
                bottom.ceil() - 269.
            ));
        }
        if let Some(hour) = self.hour {
            svg.push_str(&format!(
                r##"<rect x="{}" y="{}" width="{}" height="{}" fill="#ff8a4a" opacity="{}"/>"##,
                view.left,
                view.top,
                view.width,
                h / view.scale,
                warmth(hour) * 0.2
            ));
        } else {
            svg.push_str(&format!(r##"<defs><linearGradient id="shade" x2="0" y2="1"><stop stop-color="#0b152a" stop-opacity=".302"/><stop offset="1" stop-color="#0b152a" stop-opacity="0"/></linearGradient></defs><rect x="{}" y="{}" width="{}" height="{}" fill="url(#shade)"/>"##,
                view.left,view.top,view.width,h/view.scale*0.55));
        }
        svg.push_str("</svg>");
        // Match the web reference's composited blue silhouettes, including
        // the dawn tint applied above them by the clock.
        if self.condition == "clear" && self.day {
            svg = svg
                .replace("#276aa9", "#3768a6")
                .replace("#357fc6", "#437ac0")
                .replace("#4a95dc", "#588ed5")
                .replace("#6cb0ea", "#6fa9e6");
        }
        let land = raster(svg, self.width, self.height)?;
        Some(Layers {
            backdrop: self.backdrop(&sky, &land),
            sky,
            land,
            view,
        })
    }

    fn layers(&self, window: &mut Window) -> Option<Arc<Layers>> {
        thread_local! { static CACHE: RefCell<VecDeque<(Key, Arc<Layers>)>> = const {RefCell::new(VecDeque::new())}; }
        CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if let Some((_, layers)) = cache.iter().find(|(k, _)| k == self) {
                return Some(layers.clone());
            }
            let layers = Arc::new(self.render()?);
            if cache.len() >= 4 {
                if let Some((_, old)) = cache.pop_front() {
                    let _ = window.drop_image(old.sky.clone());
                    let _ = window.drop_image(old.land.clone());
                    if let Some(image) = &old.backdrop {
                        let _ = window.drop_image(image.clone());
                    }
                }
            }
            cache.push_back((self.clone(), layers.clone()));
            Some(layers)
        })
    }
}

fn scatter(i: usize, salt: f32) -> (f32, f32) {
    (
        (0.5 + salt * 0.137 + i as f32 * 0.7548776662).fract(),
        (0.5 + salt * 0.291 + i as f32 * 0.569840291).fract(),
    )
}

// CSS timing functions, with x as time and y as the interpolated value.
fn ease(t: f32, x1: f32, x2: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let mut u = t;
    for _ in 0..6 {
        let v = 1. - u;
        let x = 3. * u * v * (v * x1 + u * x2) + u * u * u;
        let dx = 3. * (v * v * x1 + 2. * u * v * (x2 - x1) + u * u * (1. - x2));
        if dx < 1e-6 {
            break;
        }
        u = (u - (x - t) / dx).clamp(0., 1.);
    }
    u * u * (3. - 2. * u)
}
fn alternate(t: f32, duration: f32) -> f32 {
    ease(1. - ((t.max(0.) / duration).rem_euclid(2.) - 1.).abs(), 0.42, 0.58)
}

fn paint_sky(window: &mut Window, bounds: Bounds<Pixels>, key: &Key, view: View, seconds: f32) {
    let at = |x: f32, y: f32| bounds.origin + point(px((x - view.left) * view.scale), px((y - view.top) * view.scale));
    let disc = |window: &mut Window, x: f32, y: f32, r: f32, color: Rgba| {
        let radius = px(r * view.scale);
        let b = Bounds::new(at(x, y) - point(radius, radius), size(radius * 2., radius * 2.));
        window.paint_quad(gpui::fill(b, color).corner_radii(radius));
    };
    let weather = key.condition.as_str();
    if !key.day && matches!(weather, "clear" | "partly" | "cloudy") {
        for i in 0..(view.width / 14.).round().clamp(14., 48.) as usize {
            let (x, y) = scatter(i, 1.);
            let t = (seconds - (i % 7) as f32 * 0.5).max(0.);
            let alpha = 1. - 0.8 * alternate(t, 1.5);
            let r = if i % 5 == 0 {
                1.5
            } else if i % 2 == 1 {
                1.
            } else {
                1.2
            };
            disc(
                window,
                view.left + x * view.width,
                view.top + y * (130. - view.top),
                r,
                ink_alpha(gpui::rgb(0xffffff), alpha),
            );
        }
    }
    if key.day && matches!(weather, "clear" | "partly") {
        for (x, y, delay) in [(270., 70., 0.), (292., 80., 1.6), (256., 88., 3.1)] {
            // CSS transform replaces the SVG presentation attribute once the delay elapses.
            let f = ((seconds - delay) / 16.).rem_euclid(1.);
            let (x, y) = if seconds < delay { (x, y) } else { (-380. * f, -24. * f) };
            let mut bird = PathBuilder::stroke(px(1.4 * view.scale));
            bird.move_to(at(x, y));
            bird.curve_to(at(x + 7., y), at(x + 3.5, y - 4.));
            bird.curve_to(at(x + 14., y), at(x + 10.5, y - 4.));
            if let Ok(path) = bird.build() {
                window.paint_path(
                    path,
                    ink_alpha(
                        gpui::rgb(0xffffff),
                        if seconds < delay {
                            0.8
                        } else {
                            0.8 * (f.min(1. - f) / 0.08).min(1.)
                        },
                    ),
                );
            }
        }
        let (x, y, k) = if let Some(t) = key.hour {
            let (x, y) = orbit(t);
            (x, y, 1.2)
        } else if weather == "partly" {
            (272., 62., 1.1)
        } else {
            (250., 84., 1.25)
        };
        let warm = key.hour.is_some_and(|t| warmth(t) > 0.25);
        let glow = gpui::rgb(if warm { 0xffd2a1 } else { 0xfff4b8 });
        let mut rays = PathBuilder::fill();
        for i in 0..10 {
            let (s, c) = (std::f32::consts::TAU * (seconds / 90. + i as f32 / 10.)).sin_cos();
            rays.move_to(at(x, y));
            for dx in [-9., 9.] {
                rays.line_to(at(x + k * (dx * c + 120. * s), y + k * (dx * s - 120. * c)));
            }
            rays.close();
        }
        if let Ok(path) = rays.build() {
            window.paint_path(path, ink_alpha(glow, 0.16));
        }
        let pulse = 0.28 + 0.27 * alternate(seconds, 2.);
        disc(window, x, y, 34. * k, ink_alpha(glow, pulse));
        disc(window, x, y, 23. * k, ink_alpha(glow, 0.45));
        disc(window, x, y, 15. * k, gpui::rgb(if warm { 0xffb066 } else { 0xffe27a }));
    }
    if !key.day && matches!(weather, "clear" | "partly") {
        let (x, y, k) = if let Some(hour) = key.hour {
            let (x, y) = orbit(hour);
            (x, y, 1.25)
        } else if weather == "partly" {
            (272., 58., 1.15)
        } else {
            (252., 80., 1.3)
        };
        let color = gpui::rgb(0xf6f2dc);
        disc(
            window,
            x,
            y,
            30. * k,
            ink_alpha(color, 0.1 + 0.45 * alternate(seconds, 2.)),
        );
        let mut moon = PathBuilder::fill();
        let a = at(x + 5. * k, y - 17. * k);
        let b = at(x + 17. * k, y + 10. * k);
        let radius = |r: f32| point(px(r * k * view.scale), px(r * k * view.scale));
        moon.move_to(a);
        moon.arc_to(radius(18.), px(0.), true, false, b);
        moon.arc_to(radius(14.), px(0.), false, true, a);
        moon.close();
        if let Ok(path) = moon.build() {
            window.paint_path(path, color);
        }
    }
    if !key.day && weather == "clear" {
        let t = (seconds / 9.).fract();
        if (0.7..0.8).contains(&t) {
            let u = ease((t - 0.7) * 10., 0.42, 1.);
            let (x, y) = (190. - 110. * u, 4. + 56. * u);
            let mut streak = PathBuilder::stroke(px(1.4 * view.scale));
            streak.move_to(at(x, y));
            streak.line_to(at(x - 26., y + 14.));
            if let Ok(path) = streak.build() {
                window.paint_path(
                    path,
                    ink_alpha(
                        gpui::rgb(0xffffff),
                        0.9 * if t < 0.72 {
                            ease((t - 0.7) / 0.02, 0.42, 1.)
                        } else {
                            1. - ease((t - 0.72) / 0.08, 0.42, 1.)
                        },
                    ),
                );
            }
        }
    }
    let (rain, snow) = match weather {
        "rain" => (36., 0.),
        "storm" => (46., 0.),
        "drizzle" => (16., 0.),
        "snow" => (0., 42.),
        "freezing" => (14., 16.),
        _ => (0., 0.),
    };
    for i in 0..(rain * view.width / 400.).ceil() as usize {
        let elapsed = seconds - (i % 7) as f32 * 0.17;
        let t = (elapsed.max(0.) / 1.1).fract();
        let (u, v) = scatter(i, 3.);
        let (x, y) = (
            view.left + u * view.width - 22. * t,
            60. + v * 50. + if elapsed < 0. { 0. } else { 90. * t - 10. },
        );
        let mut drop = PathBuilder::stroke(px(view.scale * if weather == "drizzle" { 1. } else { 1.6 }));
        drop.move_to(at(x, y));
        drop.line_to(at(x - 5., y + 14.));
        if let Ok(path) = drop.build() {
            window.paint_path(
                path,
                ink_alpha(
                    gpui::rgb(0xd6eaff),
                    0.75 * if elapsed < 0. {
                        1.
                    } else {
                        (t / 0.15).min((1. - t) / 0.85)
                    },
                ),
            );
        }
    }
    for i in 0..(snow * view.width / 400.).ceil() as usize {
        let elapsed = seconds - (i % 9) as f32 * 0.38;
        let t = (elapsed.max(0.) / 4.).fract();
        let (u, v) = scatter(i, 5.);
        let dx = if t < 0.5 { 16. * t } else { 22. - 28. * t };
        disc(
            window,
            view.left + u * view.width + dx,
            52. + v * 44.
                + if elapsed < 0. {
                    6.
                } else if t < 0.5 {
                    92. * t
                } else {
                    1. + 90. * t
                },
            if i % 3 == 0 { 2.4 } else { 1.6 },
            ink_alpha(
                gpui::rgb(0xffffff),
                if elapsed < 0. {
                    1.
                } else {
                    (t / 0.12).min((1. - t) / 0.88)
                },
            ),
        );
    }
    if weather == "clear" {
        return;
    }
    let light = if key.day { 0xffffff } else { 0xc5cce0 };
    let grey = if key.day { 0xdfe5ec } else { 0x8d97ae };
    let dark = if key.day { 0x8c9ab0 } else { 0x5b657f };
    let storm = if key.day { 0x5b6486 } else { 0x3d4461 };
    let drift = |delay: f32| alternate(seconds - delay, 7.);
    let mut cloud = |x: f32, y: f32, k: f32, color: u32, alpha: f32, delay: f32| {
        let pos = |a: f32, b: f32| at(x + k * (a + 10. * drift(delay)), y + k * b);
        let mut pen = PathBuilder::fill();
        pen.move_to(pos(18., 38.));
        for (r, a, b) in [(12., 16., 14.), (16., 46., 8.), (14., 66., 22.), (9., 64., 38.)] {
            let radius = px(view.scale * k * r);
            pen.arc_to(point(radius, radius), px(0.), false, true, pos(a, b));
        }
        pen.close();
        if let Ok(path) = pen.build() {
            window.paint_path(path, ink_alpha(gpui::rgb(color), alpha));
        }
    };
    match weather {
        "partly" => cloud(186., 50., 1.5, light, 1., 0.),
        "cloudy" => {
            cloud(196., 58., 1.4, grey, 1., 1.);
            cloud(104., 66., 1., light, 0.85, 2.);
        }
        "fog" => cloud(190., 60., 1.3, grey, 1., 0.),
        "snow" => {
            cloud(194., 52., 1.6, light, 0.9, 0.);
            cloud(104., 62., 1.15, light, 0.75, 1.2);
        }
        "storm" => {
            cloud(180., 44., 1.8, storm, 1., 0.);
            cloud(92., 56., 1.3, storm, 0.85, 1.1);
        }
        _ => {
            let color = if weather == "freezing" { grey } else { dark };
            cloud(190., 48., 1.7, color, 1., 0.);
            cloud(98., 58., 1.2, color, 0.8, 1.4);
        }
    }
    let shade = match weather {
        "storm" => storm,
        "rain" | "drizzle" => dark,
        _ if key.day => light,
        _ => grey,
    };
    for k in (view.left / 400.).floor() as i32..=((view.left + view.width) / 400.).floor() as i32 {
        if k != 0 {
            cloud(
                k as f32 * 400. + if k % 2 != 0 { 40. } else { 250. },
                68.,
                1.,
                shade,
                if weather == "storm" { 0.35 } else { 0.55 },
                k as f32,
            );
        }
    }
    if weather == "storm" {
        let t = (seconds / 4.).fract();
        if (0.63..0.67).contains(&t) || t >= 0.71 {
            let corners = gpui::Corners::all(px(DASHBOARD_CARD_RADIUS));
            window.paint_quad(gpui::fill(bounds, gpui::rgba(0xffffff38)).corner_radii(corners));
        }
        let mut bolt = PathBuilder::fill();
        bolt.add_polygon(
            &[
                at(262., 100.),
                at(248., 130.),
                at(259., 130.),
                at(252., 158.),
                at(278., 122.),
                at(266., 122.),
                at(272., 100.),
            ],
            true,
        );
        if let Ok(path) = bolt.build() {
            window.paint_path(
                path,
                ink_alpha(
                    gpui::rgb(0xffe27a),
                    if (0.63..0.7).contains(&t) || (0.71..1.).contains(&t) {
                        1.
                    } else {
                        0.12
                    },
                ),
            );
        }
    }
}

fn foreground(window: &mut Window, bounds: Bounds<Pixels>, key: &Key, view: View, seconds: f32) {
    let at = |x: f32, y: f32| bounds.origin + point(px((x - view.left) * view.scale), px((y - view.top) * view.scale));
    if matches!(key.condition.as_str(), "partly" | "cloudy") {
        let color = gpui::rgb(match (key.condition.as_str(), key.day) {
            ("partly", true) => 0x6199d6,
            ("partly", false) => 0x2b396c,
            (_, true) => 0x8296ae,
            _ => 0x3d475c,
        });
        for tile in (view.left / 400.).floor() as i32..=((view.left + view.width) / 400.).floor() as i32 {
            for (x, y, k) in [(78., 138., 1.), (336., 130., 0.8)] {
                for blade in 0..3 {
                    let (sin, cos) = (std::f32::consts::TAU * (seconds / 7. + blade as f32 / 3.)).sin_cos();
                    let p = |a: f32, b: f32| {
                        at(
                            tile as f32 * 400. + x + k * (a * cos - b * sin),
                            y + k * (a * sin + b * cos - 34.),
                        )
                    };
                    let mut pen = PathBuilder::fill();
                    pen.add_polygon(&[p(0., 0.), p(-1., -17.), p(0., -19.), p(1., -17.)], true);
                    if let Ok(path) = pen.build() {
                        window.paint_path(path, color);
                    }
                }
            }
        }
    }
    if !key.day && matches!(key.condition.as_str(), "clear" | "partly") {
        for tile in (view.left / 400.).floor() as i32..=((view.left + view.width) / 400.).floor() as i32 {
            for (index, (x, y)) in [
                (52., 248.),
                (96., 256.),
                (150., 244.),
                (226., 252.),
                (286., 246.),
                (334., 254.),
                (372., 246.),
            ]
            .into_iter()
            .enumerate()
            {
                let x = tile as f32 * 400. + if tile % 2 == 0 { x } else { 400. - x };
                let r = px(1.5 * view.scale);
                let alpha = 1. - 0.8 * alternate(seconds - index as f32 * 0.45, 1.5);
                let b = Bounds::new(at(x, y) - point(r, r), size(r * 2., r * 2.));
                window.paint_quad(gpui::fill(b, ink_alpha(gpui::rgb(0xffe27a), alpha)).corner_radii(r));
            }
        }
        let mut entry = PathBuilder::fill();
        entry.add_polygon(&[at(196., 190.), at(190., 204.), at(202., 204.)], true);
        if let Ok(path) = entry.build() {
            window.paint_path(path, ink_alpha(gpui::rgb(0xffb347), 1. - 0.8 * alternate(seconds, 1.1)));
        }
        let f = alternate(seconds, 0.9);
        let p = |x: f32, y: f32| at(230. + x * (1. - 0.18 * f), 200. + y * (1. + 0.18 * f));
        for (w, h, control, color) in [(4., 11., 5., 0xff8a3d), (2., 7., 4., 0xffe27a)] {
            let mut flame = PathBuilder::fill();
            flame.move_to(p(0., 0.));
            flame.curve_to(p(0., -h), p(-w, -control));
            flame.curve_to(p(0., 0.), p(w, -control));
            flame.close();
            if let Ok(path) = flame.build() {
                window.paint_path(path, gpui::rgb(color));
            }
        }
        let r = px(16. * view.scale);
        window.paint_quad(
            gpui::fill(
                Bounds::new(at(230., 196.) - point(r, r), size(r * 2., r * 2.)),
                ink_alpha(gpui::rgb(0xffb347), 0.14 + 0.41 * alternate(seconds, 2.)),
            )
            .corner_radii(r),
        );
    }
    match key.condition.as_str() {
        "fog" => {
            let color = ink_alpha(gpui::rgb(if key.day { 0xffffff } else { 0x9aa3ae }), 0.55);
            for k in (view.left / 400.).floor() as i32..=((view.left + view.width) / 400.).floor() as i32 {
                for (x, y, w, delay) in [(0., 150., 300., 0.), (90., 170., 310., 1.1), (20., 192., 260., 2.2)] {
                    let dx = 26. * alternate(seconds - delay, 7.);
                    let b = Bounds::new(
                        at(k as f32 * 400. + x + dx, y),
                        size(px(w * view.scale), px(14. * view.scale)),
                    );
                    window.paint_quad(gpui::fill(b, color).corner_radii(px(7. * view.scale)));
                }
            }
        }
        "rain" | "drizzle" | "storm" => {
            let count = if key.condition == "drizzle" { 3 } else { 6 };
            for (index, (x, y)) in [
                (70., 224.),
                (150., 218.),
                (235., 226.),
                (318., 216.),
                (190., 232.),
                (110., 232.),
            ]
            .into_iter()
            .take(count)
            .enumerate()
            {
                let elapsed = seconds - index as f32 * 0.45;
                if elapsed < 0. {
                    continue;
                }
                let f = ease((elapsed / 2.).fract(), 0., 0.58);
                let r = 0.2 + 1.2 * f;
                let mut pen = PathBuilder::stroke(px(view.scale * r));
                for i in 0..=32 {
                    let (s, c) = (i as f32 * std::f32::consts::TAU / 32.).sin_cos();
                    let p = at(x + 12. * r * c, y + 3. * r * s);
                    if i == 0 {
                        pen.move_to(p)
                    } else {
                        pen.line_to(p)
                    }
                }
                if let Ok(path) = pen.build() {
                    window.paint_path(path, ink_alpha(gpui::rgb(0xffffff), 0.8 * (1. - f)));
                }
            }
        }
        _ => {}
    }
}

pub(super) fn scene(
    condition: String,
    day: bool,
    hour: Option<f32>,
    lift: f32,
    start: Instant,
    preview_seconds: Option<f32>,
    picker: bool,
    pending: std::rc::Rc<std::cell::Cell<bool>>,
) -> AnyElement {
    gpui::canvas(
        move |bounds, window, _| {
            let dpi = window.scale_factor();
            let key = Key {
                condition,
                day,
                hour,
                lift,
                dpi,
                width: (f32::from(bounds.size.width) * dpi).round() as u32,
                height: (f32::from(bounds.size.height) * dpi).round() as u32,
            };
            let layers = key.layers(window)?;
            Some((key, layers))
        },
        move |bounds, scene, window, cx| {
            let Some((key, layers)) = scene else { return };
            let visible = bounds.intersect(&window.content_mask().bounds);
            if visible.size.width <= px(0.) || visible.size.height <= px(0.) {
                return;
            }
            let corners = gpui::Corners::all(px(DASHBOARD_CARD_RADIUS)).clamp_radii_for_quad_size(bounds.size);
            let _ = window.paint_image(bounds, corners, layers.sky.clone(), 0, false);
            let seconds = preview_seconds.unwrap_or_else(|| start.elapsed().as_secs_f32());
            window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
                paint_sky(window, bounds, &key, layers.view, seconds);
                let _ = window.paint_image(bounds, corners, layers.land.clone(), 0, false);
                foreground(window, bounds, &key, layers.view, seconds);
                if let Some(image) = layers.backdrop.as_ref().filter(|_| picker || key.lift > 0.) {
                    let w = (bounds.size.width - px(40.)).min(px(if picker {
                        f32::MAX
                    } else if bounds.size.height >= px(450.) && bounds.size.width >= px(480.) {
                        760.
                    } else {
                        520.
                    }));
                    let h = px(if picker { 42. } else { key.lift + 8. });
                    let bar = Bounds::new(
                        point(bounds.center().x - w / 2., bounds.bottom() - px(16.) - h),
                        size(w, h),
                    );
                    let _ = window.paint_image(
                        bar,
                        gpui::Corners::all(px(if picker { 14. } else { 18. })),
                        image.clone(),
                        0,
                        false,
                    );
                }
            });
            // One wake-up for both cards. A fully clipped board never queues
            // another frame, and very fast displays cannot busy-loop the shell.
            if preview_seconds.is_none() && !cfg!(test) && !window.image_animations_paused() && !pending.replace(true) {
                let view = window.current_view();
                window
                    .spawn(cx, async move |cx| {
                        gpui::Timer::after(std::time::Duration::from_millis(16)).await;
                        pending.set(false);
                        let _ = cx.update(|_, cx| cx.notify(view));
                    })
                    .detach();
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dashboard_scene_tall_forecast_has_solid_ground_below_dock() {
        for (condition, day) in [("partly", true), ("clear", false), ("snow", true)] {
            let key = Key {
                condition: condition.into(),
                day,
                hour: None,
                width: 309,
                height: 458,
                dpi: 1.,
                lift: weather::dock_height(309., 458.) - 8.,
            };
            let layers = key.render().unwrap();
            for image in [&layers.land, layers.backdrop.as_ref().unwrap()] {
                let bytes = image.as_bytes(0).unwrap();
                let expected = &bytes[bytes.len() - 4..];
                assert_eq!(expected[3], 255);
                let last_row = image.size(0).width.0 as usize * 4;
                assert!(bytes[bytes.len() - last_row..]
                    .chunks_exact(4)
                    .all(|pixel| pixel == expected));
                if condition == "partly" {
                    assert_eq!(expected, [0x8f, 0x5a, 0x2a, 255]);
                }
            }
        }
    }

    #[test]
    fn dashboard_scene_web_animation_phases() {
        for (elapsed, expected) in [(0., 0.), (1., 0.5), (2., 1.), (3., 0.5), (4., 0.)] {
            assert!((alternate(elapsed, 2.) - expected).abs() < 0.0001);
        }
        assert!((ease(0.5, 0.42, 1.) - 0.31536).abs() < 0.0001);
        assert!((ease(0.5, 0., 0.58) - 0.68464).abs() < 0.0001);
        let dock = weather::dock_height(490., 458.);
        let view = View::new(490., 458., dock - 8.);
        assert_eq!(dock, 188.);
        assert!((view.left + 120.47).abs() < 0.1);
        assert!((view.top + 123.636).abs() < 0.01);
    }

    #[test]
    fn dashboard_landscape_matches_web_card_coordinates() {
        let view = View::new(490., 278., 0.);
        assert!(((250. - view.left) * view.scale - 283.225).abs() < 0.1);
        assert!(((84. - view.top) * view.scale - 158.74).abs() < 0.1);
        let clock = View::new(1003., 278., 0.);
        let (x, y) = orbit(6. + 26. / 60.);
        assert!(((x - clock.left) * clock.scale - 431.7).abs() < 1.);
        assert!(((y - clock.top) * clock.scale - 198.5).abs() < 1.);
        for condition in [
            "clear", "partly", "cloudy", "rain", "storm", "fog", "snow", "drizzle", "freezing",
        ] {
            for day in [false, true] {
                let key = Key {
                    condition: condition.into(),
                    day,
                    hour: None,
                    lift: 0.,
                    width: 490,
                    height: 278,
                    dpi: 1.,
                };
                assert!(key.render().is_some(), "{condition} {day}");
            }
        }
    }
}
