//! Native, clipped decorative layers for dashboard widgets.
use super::*;
use crate::ui::icon;
use std::{cell::RefCell, collections::VecDeque, sync::Arc};

pub(super) fn weekday(day: chrono::Weekday) -> String {
    static CALENDAR: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    let calendar = CALENDAR
        .get_or_init(|| serde_json::from_str(include_str!("../../assets/dashboard/calendar.json")).unwrap_or_default());
    calendar[crate::i18n::language()]["days"][day.num_days_from_monday() as usize]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

fn scene_cover(path: &str, aspect: u32, window: &mut Window) -> Option<Arc<gpui::RenderImage>> {
    type Scene = (String, u32, Arc<gpui::RenderImage>);
    thread_local! {
        static SCENES: RefCell<VecDeque<Scene>> = const { RefCell::new(VecDeque::new()) };
    }
    SCENES.with(|cache| {
        if let Some((_, _, image)) = cache
            .borrow()
            .iter()
            .find(|(id, ratio, _)| id == path && *ratio == aspect)
        {
            return Some(image.clone());
        }
        let bytes = crate::embedded::FILES.iter().find(|(name, _)| *name == path)?.1;
        let source = crate::media::rasterize_svg(bytes, 720)?;
        let (x, y, width, height) = crate::media::aspect_rect(source.width(), source.height(), (aspect, 64));
        let mut pixels = image::imageops::crop_imm(&source, x, y, width, height).to_image();
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        let image = Arc::new(gpui::RenderImage::new([image::Frame::new(pixels)]));
        let mut cache = cache.borrow_mut();
        if cache.len() >= 4 {
            if let Some((_, _, evicted)) = cache.pop_front() {
                let _ = window.drop_image(evicted);
            }
        }
        cache.push_back((path.to_owned(), aspect, image.clone()));
        Some(image)
    })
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
    let amount = if to.0 == from.0 { 0.0 } else { (h - from.0) / (to.0 - from.0) };
    let mix = |a: u32, b: u32| {
        let channel = |shift: u32| {
            let (x, y) = (((a >> shift) & 0xff) as f32, ((b >> shift) & 0xff) as f32);
            (x + (y - x) * amount).round() / 255.0
        };
        Rgba { r: channel(16), g: channel(8), b: channel(0), a: 1.0 }
    };
    (mix(from.1, to.1), mix(from.2, to.2))
}

pub(super) fn scene_with(condition: &str, day: bool, sky: Option<(Rgba, Rgba)>) -> AnyElement {
    let path = format!("dashboard/scene-{condition}-{}.svg", if day { "day" } else { "night" });
    let (top, bottom) = match (condition, day) {
        ("clear", true) => (0x4d9de8, 0xa8d8f8),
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
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .rounded(px(DASHBOARD_CARD_RADIUS))
        .bg(match sky {
            Some((from, to)) => gpui::linear_gradient(170.0, gpui::linear_color_stop(from, 0.0), gpui::linear_color_stop(to, 1.0)),
            None => gpui::linear_gradient(160.0, gpui::linear_color_stop(gpui::rgb(top), 0.0), gpui::linear_color_stop(gpui::rgb(bottom), 1.0)),
        })
        .child(
            gpui::canvas(
                move |bounds, window, _| {
                    let width = f32::from(bounds.size.width);
                    let height = f32::from(bounds.size.height);
                    if width <= 0.0 || height <= 0.0 {
                        return None;
                    }
                    // Bucket nearby ratios so resizing does not rebuild the scene at every pixel.
                    let aspect = (64.0 * width / height).round().max(1.0) as u32;
                    scene_cover(&path, aspect, window)
                },
                |bounds, image, window, _| {
                    if let Some(image) = image {
                        // Round the card bounds, rather than the oversize image used by Cover.
                        let corners =
                            gpui::Corners::all(px(DASHBOARD_CARD_RADIUS)).clamp_radii_for_quad_size(bounds.size);
                        let _ = window.paint_image(bounds, corners, image, 0, false);
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
        .into_any_element()
}

pub(super) fn clock_face(hour: u32, minute: u32) -> AnyElement {
    use gpui::{point, PathBuilder};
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
pub(super) fn illustration(id: &str, colors: CardColors) -> AnyElement {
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
    div()
        .w(px(if id == "todos" { 200.0 } else { 240.0 }))
        .h(px(if id == "todos" { 150.0 } else { 160.0 }))
        .flex_none()
        .children(image.map(|image| gpui::img(image).size_full().object_fit(gpui::ObjectFit::Contain)))
        .into_any_element()
}

pub(super) fn background(id: &str, ink: Rgba) -> Option<AnyElement> {
    if matches!(id, "clock" | "weather") {
        return None;
    }
    let mut art = div().absolute().inset_0().overflow_hidden().rounded(px(22.0));
    match id {
        "todos" | "note" => {
            for n in 0..4 {
                art = art.child(
                    div()
                        .absolute()
                        .right(px(-12.0 + n as f32 * 18.0))
                        .bottom(px(-28.0 + n as f32 * 28.0))
                        .w(px(170.0))
                        .h(px(72.0))
                        .rounded(px(14.0))
                        .border_1()
                        .border_color(ink_alpha(ink, 0.09)),
                );
            }
        }
        "quickAccess" | "activity" => {
            for n in 0..7 {
                art = art.child(
                    div()
                        .absolute()
                        .right(px(12.0 + n as f32 * 17.0))
                        .bottom(px(-16.0))
                        .w(px(8.0))
                        .h(px(30.0 + ((n as f32).sin() + 1.0) * 34.0))
                        .rounded_full()
                        .bg(ink_alpha(ink, 0.06)),
                );
            }
        }
        "scheduled" | "focus" => {
            for n in 0..3 {
                art = art.child(
                    div()
                        .absolute()
                        .right(px(-48.0 + n as f32 * 24.0))
                        .bottom(px(-56.0 + n as f32 * 17.0))
                        .size(px(180.0 - n as f32 * 34.0))
                        .rounded_full()
                        .border_1()
                        .border_color(ink_alpha(ink, 0.10)),
                );
            }
        }
        _ => {
            for n in 0..5 {
                art = art.child(
                    div()
                        .absolute()
                        .right(px(4.0 + n as f32 * 31.0))
                        .bottom(px(12.0 + (n as f32 * 1.8).sin() * 15.0))
                        .size(px(8.0 + n as f32 * 3.0))
                        .rounded_full()
                        .bg(ink_alpha(ink, 0.07)),
                );
            }
        }
    }
    Some(art.into_any_element())
}
pub(super) fn preview(id: &str, ink: Rgba) -> AnyElement {
    let mut art = div().relative().w(px(130.0)).h(px(92.0)).flex_none().overflow_hidden();
    match id {
        "todos" => {
            for n in 0..3 {
                art = art.child(
                    div()
                        .absolute()
                        .left(px(8.0 + n as f32 * 6.0))
                        .top(px(10.0 + n as f32 * 24.0))
                        .w(px(104.0))
                        .h(px(18.0))
                        .rounded(px(7.0))
                        .bg(ink_alpha(ink, 0.10))
                        .flex()
                        .items_center()
                        .px(px(6.0))
                        .gap(px(7.0))
                        .child(
                            div()
                                .size(px(8.0))
                                .rounded(px(3.0))
                                .border_1()
                                .border_color(ink_alpha(ink, 0.5)),
                        )
                        .child(
                            div()
                                .w(px(54.0 - n as f32 * 12.0))
                                .h(px(3.0))
                                .rounded_full()
                                .bg(ink_alpha(ink, 0.35)),
                        ),
                );
            }
        }
        "quickAccess" => {
            for n in 0..3 {
                art = art.child(
                    div()
                        .absolute()
                        .left(px(7.0 + n as f32 * 29.0))
                        .top(px(12.0 + n as f32 * 14.0))
                        .w(px(52.0))
                        .h(px(37.0))
                        .rounded(px(12.0))
                        .bg(ink_alpha(ink, 0.14))
                        .border_1()
                        .border_color(ink_alpha(ink, 0.3))
                        .child(
                            div()
                                .absolute()
                                .bottom(px(-4.0))
                                .left(px(9.0))
                                .size(px(9.0))
                                .rounded(px(2.0))
                                .bg(ink_alpha(ink, 0.2)),
                        ),
                );
            }
        }
        "activity" => {
            for n in 0..7 {
                art = art.child(
                    div()
                        .absolute()
                        .left(px(12.0 + n as f32 * 15.0))
                        .bottom(px(24.0))
                        .w(px(7.0))
                        .h(px(14.0 + ((n as f32).sin() + 1.0) * 22.0))
                        .rounded_full()
                        .bg(ink_alpha(ink, 0.4)),
                );
            }
        }
        "scheduled" => {
            art = art
                .child(
                    div()
                        .absolute()
                        .left(px(16.0))
                        .top(px(9.0))
                        .w(px(80.0))
                        .h(px(70.0))
                        .rounded(px(12.0))
                        .border_2()
                        .border_color(ink_alpha(ink, 0.35))
                        .child(div().w_full().h(px(18.0)).rounded_t(px(10.0)).bg(ink_alpha(ink, 0.3)))
                        .child(
                            div()
                                .absolute()
                                .top(px(29.0))
                                .left(px(29.0))
                                .size(px(24.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon("icons/lucide-check.svg", 20.0, ink)),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(2.0))
                        .bottom(px(4.0))
                        .w(px(65.0))
                        .h(px(38.0))
                        .rounded(px(10.0))
                        .bg(ink_alpha(ink, 0.18))
                        .border_1()
                        .border_color(ink_alpha(ink, 0.45)),
                );
        }
        _ => {
            art = art.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(super::workspace::glyph(id), 54.0, ink_alpha(ink, 0.55))),
            );
        }
    }
    art.into_any_element()
}

pub(super) fn empty_stack() -> AnyElement {
    let mut stack = div().relative().w(px(150.0)).h(px(150.0)).flex_none();
    for (index, id) in ["todos", "quickAccess", "scheduled"].into_iter().enumerate() {
        stack = stack.child(
            div()
                .absolute()
                .top(px(9.0 + index as f32 * 8.0))
                .left(px(2.0 + index as f32 * 19.0))
                .w(px(104.0))
                .h(px(124.0))
                .rounded(px(16.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(Theme::surface_raised())
                .shadow_md()
                .overflow_hidden()
                .child(preview(id, Theme::text_tertiary())),
        );
    }
    stack.into_any_element()
}

pub(super) fn focus_ring(progress: f32, ink: Rgba) -> AnyElement {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let radius = (f32::from(bounds.size.width.min(bounds.size.height)) - 12.0) / 2.0;
            if radius <= 0.0 {
                return;
            }
            for (fraction, color) in [(1.0, ink_alpha(ink, 0.15)), (progress.clamp(0.0, 1.0), ink)] {
                if fraction <= 0.0 {
                    continue;
                }
                let mut path = gpui::PathBuilder::stroke(px(4.0));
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
