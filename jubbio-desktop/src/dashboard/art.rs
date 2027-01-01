//! Native, clipped decorative layers for dashboard widgets.
use super::*;
use crate::ui::icon;
use std::sync::Arc;

pub(super) fn weekday(day: chrono::Weekday) -> String {
    static CALENDAR: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    let calendar = CALENDAR
        .get_or_init(|| serde_json::from_str(include_str!("../../assets/dashboard/calendar.json")).unwrap_or_default());
    calendar[crate::i18n::language()]["days"][day.num_days_from_monday() as usize]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

/// `skyGradient` of clockSky.ts: the sky colours at `hour`, interpolated between fixed keyframes.
pub(super) fn sky(hour: f32) -> (Rgba, Rgba) {
    const KEYS: [(f32, u32, u32); 9] = [
        (0.0, 0x0b1330, 0x1d2a5c),
        (4.5, 0x141b45, 0x3a3470),
        (6.5, 0x3b5ba8, 0xf0a27a),
        (9.0, 0x4d9de8, 0xa8d8f8),
        (15.0, 0x4d9de8, 0x9cd0f5),
        (17.5, 0x4f7fc4, 0xf3b27a),
        (19.0, 0x3b3f84, 0xe4755f),
        (20.5, 0x1a2250, 0x4a3a78),
        (24.0, 0x0b1330, 0x1d2a5c),
    ];
    let h = hour.rem_euclid(24.0);
    let next = KEYS.iter().position(|key| key.0 > h);
    let from = KEYS[next.map_or(KEYS.len() - 1, |n| n.saturating_sub(1))];
    let to = KEYS[next.unwrap_or(KEYS.len() - 1)];
    let amount = if to.0 == from.0 {
        0.0
    } else {
        (h - from.0) / (to.0 - from.0)
    };
    let mix = |a: u32, b: u32| {
        let channel = |shift: u32| {
            let (x, y) = (((a >> shift) & 0xff) as f32, ((b >> shift) & 0xff) as f32);
            (x + (y - x) * amount).round() / 255.0
        };
        Rgba {
            r: channel(16),
            g: channel(8),
            b: channel(0),
            a: 1.0,
        }
    };
    (mix(from.1, to.1), mix(from.2, to.2))
}

pub(super) fn clock_face(hour: u32, minute: u32) -> AnyElement {
    use gpui::{PathBuilder, point};
    div()
        .absolute()
        .top(px(16.0))
        .right(px(16.0))
        .size(px(74.0))
        .rounded_full()
        .border_1()
        .border_color(gpui::rgba(0xffffffa0))
        .bg(gpui::rgba(0xffffff1f))
        .child(
            gpui::canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let center = bounds.center();
                    let angle = |degrees: f32| degrees.to_radians() - std::f32::consts::FRAC_PI_2;
                    for (degrees, length, width) in [
                        (hour as f32 * 30.0 + minute as f32 / 2.0, 18.0, 3.0),
                        (minute as f32 * 6.0, 26.0, 2.0),
                    ] {
                        let a = angle(degrees);
                        let mut line = PathBuilder::stroke(px(width));
                        line.move_to(center);
                        line.line_to(point(center.x + px(a.cos() * length), center.y + px(a.sin() * length)));
                        if let Ok(path) = line.build() {
                            window.paint_path(path, gpui::rgb(0xffffff));
                        }
                    }
                    for degree in [0.0, 90.0, 180.0, 270.0] {
                        let a = angle(degree);
                        let mut line = PathBuilder::stroke(px(2.0));
                        line.move_to(point(center.x + px(a.cos() * 29.0), center.y + px(a.sin() * 29.0)));
                        line.line_to(point(center.x + px(a.cos() * 33.0), center.y + px(a.sin() * 33.0)));
                        if let Ok(path) = line.build() {
                            window.paint_path(path, gpui::rgba(0xffffffb0));
                        }
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .absolute()
                .top(px(32.5))
                .left(px(32.5))
                .size(px(7.0))
                .rounded_full()
                .bg(gpui::rgb(0xffffff)),
        )
        .into_any_element()
}

/// The original React SVG paths, rasterized once at 3x and shared across renders.
/// A small bounded cache avoids decoding artwork on every animation tick.
pub(super) fn illustration(id: &str, colors: CardColors, width: f32) -> AnyElement {
    use std::{cell::RefCell, collections::VecDeque, sync::Arc};
    thread_local! {static CACHE:RefCell<VecDeque<(String,Arc<gpui::RenderImage>)>>=const{RefCell::new(VecDeque::new())};}
    let palette = if colors.fill == gpui::rgb(0xf3eddc) {
        "cream"
    } else if colors.fill == gpui::rgb(0xdfd5ef) {
        "lavender"
    } else if colors.fill == gpui::rgb(0xd0e3d8) {
        "mint"
    } else if colors.fill == gpui::rgb(0xedc9ae) {
        "peach"
    } else if colors.fill == gpui::rgb(0x302b38) {
        "plum"
    } else {
        "navy"
    };
    let library = id == "library-quests";
    let id = if library { "quests" } else { id };
    let key = format!("{id}-{palette}");
    let image = CACHE.with(|cache| {
        if let Some((_, image)) = cache.borrow().iter().find(|(k, _)| k == &key) {
            return Some(image.clone());
        }
        let path = format!("dashboard/{key}.svg");
        let bytes = crate::embedded::FILES.iter().find(|(name, _)| *name == path)?.1;
        let mut pixels = crate::media::rasterize_svg(bytes, 720)?;
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        let image = Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)]));
        let mut cache = cache.borrow_mut();
        if cache.len() >= 12 {
            cache.pop_front();
        }
        cache.push_back((key, image.clone()));
        Some(image)
    });
    let (w, h) = match id {
        "scheduled" | "todos" => {
            let w = ((width - 34.) * 0.60).clamp(1., 176.);
            (w, w * if id == "todos" { 0.75 } else { 2. / 3. })
        }
        "liveFeed" => {
            let w = ((width - 42.) * 0.64).clamp(1., 190.);
            (w, w * 150. / 220.)
        }
        "quests" if library => (275., 104.),
        "quests" => {
            // Match the SVG viewBox before laying out the image so GPUI cannot crop its lower edge.
            let h = if width >= 514. { 118. } else { 76. };
            let w = (if width >= 514. {
                (width - 36.) * 0.405
            } else {
                width - 36.
            })
            .clamp(1., 300.)
            .min(h * 300. / 108.);
            (w, h)
        }
        _ => (width.clamp(1., 300.), 118.),
    };
    div()
        .relative()
        .w(px(w))
        .h(px(h))
        .flex_none()
        .children(image.map(|image| gpui::img(image).size_full().object_fit(gpui::ObjectFit::Contain)))
        .when(id == "quests", |d| {
            d.child(
                div()
                    .absolute()
                    .left(px(w / 2. - 22.))
                    .top(px(h * 0.7 - 22.))
                    .child(crate::ui::JubitIcon::new().size(44.)),
            )
        })
        .when(id == "liveFeed", |d| {
            // SVG text is omitted by the rasterizer. Use the same localized badge as the stream.
            let unit = w / 220.;
            d.child(
                div()
                    .absolute()
                    .left(px(68. * unit))
                    .top(px(40. * unit))
                    .text_size(px(8.5 * unit))
                    .line_height(px(10. * unit))
                    .font_weight(FontWeight::BOLD)
                    .text_color(gpui::white())
                    .child(tr("creatorPanel.liveBadge")),
            )
        })
        .into_any_element()
}

/// Two tilted sheets and three overlapping avatars from .emptyDrawing / .bubbles.
pub(super) fn quick_drawing(colors: CardColors, tones: workspace::Tones) -> AnyElement {
    use gpui::{PathBuilder, point};
    let draw = gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (sin, cos) = 8_f32.to_radians().sin_cos();
            let at = |x: f32, y: f32| bounds.center() + point(px(cos * x - sin * y), px(sin * x + cos * y));
            let mut shape = |x: f32, y: f32, w: f32, h: f32, r: f32, color: Rgba| {
                let mut path = PathBuilder::fill();
                for corner in 0..4 {
                    let dx = if corner == 0 || corner == 3 { w - r } else { r - w };
                    let dy = if corner < 2 { h - r } else { r - h };
                    for step in 0..=12 {
                        let a = std::f32::consts::FRAC_PI_2 * (corner as f32 + step as f32 / 12.);
                        let p = at(x + dx + r * a.cos(), y + dy + r * a.sin());
                        if corner == 0 && step == 0 {
                            path.move_to(p)
                        } else {
                            path.line_to(p)
                        }
                    }
                }
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            shape(-8., 8., 44., 50., 13., tones.border);
            shape(-8., 8., 43., 49., 12., colors.fill);
            shape(0., 0., 44., 50., 13., tones.border);
            shape(0., 0., 43., 49., 12., tones.overlay);
            for x in [-22., 0., 22.] {
                shape(x, 0., 17., 17., 17., ink_alpha(tones.secondary, 0.65));
                shape(
                    x,
                    0.,
                    15.5,
                    15.5,
                    15.5,
                    if x == 0. { colors.fill } else { tones.overlay },
                );
            }
        },
    );
    draw.w(px(88.)).h(px(100.)).flex_none().into_any_element()
}

/// CSS saturate(.6) on the preview of an already selected widget.
pub(super) fn preview_color(color: Rgba, added: bool) -> Rgba {
    if !added {
        return color;
    }
    let gray = 0.4 * (0.213 * color.r + 0.715 * color.g + 0.072 * color.b);
    Rgba {
        r: gray + 0.6 * color.r,
        g: gray + 0.6 * color.g,
        b: gray + 0.6 * color.b,
        ..color
    }
}

/// LibraryArt in Dashboard.tsx, shared by the chooser and the empty dashboard.
pub(super) fn preview(id: &str, ink: Rgba) -> AnyElement {
    let row = || div().flex_none().flex().items_center().justify_center().text_color(ink);
    let line = |width, opacity| div().w(px(width)).h(px(6.)).rounded(px(3.)).bg(ink_alpha(ink, opacity));
    let symbol = |path: &'static str, w, h| gpui::svg().path(path).w(px(w)).h(px(h)).text_color(ink);
    match id {
        "todos" => row()
            .flex_col()
            .w(px(120.))
            .gap(px(9.))
            .items_start()
            .children([84., 100., 66.].into_iter().enumerate().map(|(i, width)| {
                div()
                    .relative()
                    .ml(px(20.))
                    .h(px(6.))
                    .opacity(0.3)
                    .child(line(width, 1.))
                    .child(
                        div()
                            .absolute()
                            .top(px(-4.))
                            .left(px(-20.))
                            .size(px(14.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(ink)
                            .when(i == 0, |d| d.bg(ink)),
                    )
            }))
            .into_any_element(),
        "links" | "quickAccess" => {
            let chats = id == "quickAccess";
            row()
                .gap(px(if chats { 10. } else { 9. }))
                .children((0..if chats { 4 } else { 3 }).map(|i| {
                    div()
                        .size(px(34.))
                        .rounded(px(if chats { 17. } else { 10. }))
                        .bg(ink_alpha(ink, if i % 2 == 0 { 0.3 } else { 0.6 }))
                }))
                .into_any_element()
        }
        "activity" => row()
            .gap(px(6.))
            .h(px(52.))
            .children(
                [14., 28., 40., 22., 46., 30., 16.]
                    .into_iter()
                    .enumerate()
                    .map(|(i, h)| {
                        div()
                            .w(px(6.))
                            .h(px(h))
                            .rounded(px(4.))
                            .bg(ink_alpha(ink, if i % 2 == 0 { 0.45 } else { 0.85 }))
                    }),
            )
            .into_any_element(),
        "clock" => symbol("dashboard/library-clock.svg", 66., 66.).into_any_element(),
        "note" => symbol("dashboard/library-note.svg", 126., 74.).into_any_element(),
        "focus" => row()
            .relative()
            .size(px(74.))
            .text_size(px(14.))
            .line_height(px(21.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(symbol("dashboard/library-focus.svg", 74., 74.)),
            )
            .child("25:00")
            .into_any_element(),
        "liveFeed" => row()
            .relative()
            .w(px(132.))
            .h(px(74.))
            .rounded(px(10.))
            .border_1()
            .border_color(ink)
            .bg(ink_alpha(ink, 0.14))
            .child(icon("icons/solar-play-bold.svg", 24., ink))
            .child(
                div()
                    .absolute()
                    .left(px(8.))
                    .top(px(8.))
                    .px(px(5.))
                    .py(px(1.))
                    .rounded(px(4.))
                    .bg(gpui::rgb(0xac3552))
                    .text_color(gpui::white())
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(8.))
                    .line_height(px(12.))
                    .child("LIVE"),
            )
            .into_any_element(),
        "scheduled" => row()
            .gap(px(14.))
            .child(
                row()
                    .w(px(50.))
                    .h(px(58.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(ink)
                    .bg(ink_alpha(ink, 0.14))
                    .text_size(px(22.))
                    .line_height(px(33.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("28"),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(9.))
                    .child(line(56., 0.35))
                    .child(line(36.4, 0.35)),
            )
            .into_any_element(),
        "weather" => row()
            .gap(px(10.))
            .child(icon("icons/solar-cloud-sun-bold-duotone.svg", 44., ink))
            .child(
                row()
                    .text_size(px(34.))
                    .line_height(px(51.))
                    .font_weight(FontWeight::MEDIUM)
                    .children(["2", "1", "°"].map(|ch| div().mr(px(-2.04)).child(ch))),
            )
            .into_any_element(),
        "quests" => illustration(
            "library-quests",
            CardColors {
                fill: gpui::rgb(0xd0e3d8),
                ink,
            },
            275.,
        ),
        _ => div().into_any_element(),
    }
}

pub(super) fn empty_stack() -> AnyElement {
    static STACKS: [std::sync::OnceLock<Arc<gpui::RenderImage>>; 2] = [const { std::sync::OnceLock::new() }; 2];
    let rtl = crate::i18n::rtl();
    let image = STACKS[usize::from(rtl)].get_or_init(|| {
        let mut svg = include_str!("../../assets/dashboard/empty-stack.svg").to_owned();
        if rtl {
            // The headings and the darker avatar change sides with the text direction.
            for (from, to) in [
                (r#"x="13" y="15" width="40.7""#, r#"x="46.3" y="15" width="40.7""#),
                (r#"x="13" y="15" width="34""#, r#"x="53" y="15" width="34""#),
                (r#"<circle cx="29" cy="43""#, r#"<circle cx="@" cy="43""#),
                (r#"<circle cx="71" cy="43""#, r#"<circle cx="29" cy="43""#),
                ("@", "71"),
            ] {
                svg = svg.replace(from, to);
            }
        }
        let mut pixels = crate::media::rasterize_svg(svg.as_bytes(), 570)
            .expect("embedded dashboard illustration");
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)]))
    });
    // The picture has room for the turned corners and the shadows.
    div()
        .relative()
        .flex_none()
        .size(px(150.0))
        .child(gpui::img(image.clone()).absolute().left(px(-20.0)).top(px(-10.0)).size(px(190.0)))
        .into_any_element()
}

pub(super) fn focus_ring(progress: f32, ink: Rgba, track: Rgba) -> AnyElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let unit = f32::from(bounds.size.width.min(bounds.size.height)) / 120.;
            let radius = 54. * unit;
            if radius <= 0.0 {
                return;
            }
            for (fraction, color) in [(1.0, track), (progress.clamp(0.0, 1.0), ink)] {
                if fraction <= 0.0 {
                    continue;
                }
                let mut path = gpui::PathBuilder::stroke(px(5. * unit));
                for step in 0..=64 {
                    let angle = std::f32::consts::TAU * fraction * step as f32 / 64.0 - std::f32::consts::FRAC_PI_2;
                    let point = gpui::point(center.x + px(angle.cos() * radius), center.y + px(angle.sin() * radius));
                    if step == 0 {
                        path.move_to(point);
                    } else {
                        path.line_to(point);
                    }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}
