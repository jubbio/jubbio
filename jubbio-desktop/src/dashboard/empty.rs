//! The home page without widgets (`.emptyBoard` in dashboard.module.css): four example cards standing at the
//! sides, a soft light over the whole page and the invitation in the middle.
use super::*;
use crate::{account_suggestions::drawing, ui::icon};
use gpui::{linear_color_stop, linear_gradient, paint_fade, relative, RenderImage};
use std::sync::{Arc, OnceLock};

type Image = Arc<RenderImage>;

/// The side cards, drawn once per language and screen scale.
#[derive(Default)]
pub(crate) struct Ghosts {
    key: Option<(&'static str, u32)>,
    cards: Vec<Image>,
}

const W: f32 = 232.;
const H: f32 = 264.;
/// Room for the shadow around the flat card, and around the turned one.
const ROOM: f32 = 64.;
const MARGIN: f32 = 72.;
/// `.ghosts > div`: how wide a side is.
const SIDE: f32 = 340.;

struct Ghost {
    id: &'static str,
    right: bool,
    /// From the outer edge of its side.
    inset: f32,
    /// From the middle of the page.
    top: f32,
}

const GHOSTS: [Ghost; 4] = [
    Ghost { id: "todos", right: false, inset: 28., top: -292. },
    Ghost { id: "activity", right: false, inset: 84., top: 28. },
    Ghost { id: "liveFeed", right: true, inset: 84., top: -292. },
    Ghost { id: "scheduled", right: true, inset: 28., top: 28. },
];

/// One elliptical `radial-gradient` in shares of its box, fading to nothing at `end` of its radii.
struct Light {
    at: (f32, f32),
    radii: (f32, f32),
    end: f32,
    color: u32,
}

/// Paints lights into a small picture that is stretched over its box. The first one is on top.
fn lights(width: u32, height: u32, all: &[Light]) -> Image {
    let picture = image::RgbaImage::from_fn(width, height, |x, y| {
        let (x, y) = ((x as f32 + 0.5) / width as f32, (y as f32 + 0.5) / height as f32);
        let mut sum = [0f32; 4];
        for light in all {
            let far = ((x - light.at.0) / light.radii.0).hypot((y - light.at.1) / light.radii.1);
            let color: Rgba = gpui::rgba(light.color);
            let alpha = color.a * (1. - far / light.end).max(0.) * (1. - sum[3]);
            for (out, part) in sum.iter_mut().zip([color.b, color.g, color.r, 1.]) {
                *out += part * alpha;
            }
        }
        let byte = |v: f32| (v * 255.).round().clamp(0., 255.) as u8;
        let a = sum[3].max(1e-6);
        image::Rgba([byte(sum[0] / a), byte(sum[1] / a), byte(sum[2] / a), byte(sum[3])])
    });
    Arc::new(RenderImage::new([image::Frame::new(picture)]))
}

fn stretched(image: Image) -> gpui::Img {
    gpui::img(image).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Fill)
}

/// `.workspace:has(.emptyBoard)`
pub(super) fn page_light() -> gpui::Img {
    static LIGHT: OnceLock<Image> = OnceLock::new();
    let corner = |x, y, color| Light { at: (x, y), radii: (0.5, 0.6), end: 0.72, color };
    let image = LIGHT.get_or_init(|| {
        lights(
            320,
            200,
            &[
                corner(0., 0., 0xe3d49e22),
                corner(1., 0., 0x8a64a61e),
                corner(0., 1., 0x7fb59a1e),
                corner(1., 1., 0x4f6fb026),
                Light { at: (0.5, 0.5), radii: (0.4, 0.45), end: 0.75, color: 0xd0e3d81c },
            ],
        )
    });
    stretched(image.clone())
}

/// The light of the year banner.
pub(crate) fn banner_light() -> gpui::Img {
    static LIGHT: OnceLock<Image> = OnceLock::new();
    let light = Light { at: (0.67, 1.4), radii: (0.38, 3.), end: 1., color: 0x483395ff };
    stretched(LIGHT.get_or_init(|| lights(512, 48, &[light])).clone())
}

/// The inside of an icon file, whose shapes use `currentColor`.
fn symbol(id: &str) -> &'static str {
    let file = match id {
        "todos" => include_str!("../../assets/icons/solar-checklist-minimalistic-bold-duotone.svg"),
        "activity" => include_str!("../../assets/icons/solar-headphones-round-bold-duotone.svg"),
        "liveFeed" => include_str!("../../assets/icons/solar-clapperboard-play-bold-duotone.svg"),
        "scheduled" => include_str!("../../assets/icons/solar-calendar-date-bold-duotone.svg"),
        _ => include_str!("../../assets/icons/solar-play-bold.svg"),
    };
    let start = file.find('>').map_or(0, |at| at + 1);
    &file[start..file.rfind("</svg>").unwrap_or(file.len())]
}

/// `LibraryArt` around its own middle. Browsers draw its 1.5px borders 1px wide.
fn art(id: &str, rtl: bool) -> String {
    let bar = |x: f32, y: f32, w: f32, h: f32, r: f32, opacity: f32| {
        format!(r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{r}" fill="currentColor" opacity="{opacity}"/>"##)
    };
    match id {
        "todos" => [(84., "currentColor"), (100., "none"), (66., "none")]
            .into_iter()
            .enumerate()
            .map(|(i, (width, fill))| {
                let y = -18. + 15. * i as f32;
                // The bars end at the right edge when text does; their boxes stay before them.
                let x = if rtl { 60. - width } else { -40. };
                format!(
                    r##"<g opacity=".3">{}<rect x="{}" y="{}" width="13" height="13" rx="3.5" fill="{fill}" stroke="currentColor"/></g>"##,
                    bar(x, y, width, 6., 3., 1.),
                    x - 19.5,
                    y - 3.5,
                )
            })
            .collect(),
        "activity" => [14., 28., 40., 22., 46., 30., 16.]
            .into_iter()
            .enumerate()
            .map(|(i, h)| bar(if rtl { 33. - 12. * i as f32 } else { -39. + 12. * i as f32 }, h / -2., 6., h, 3., if i % 2 == 0 { 0.45 } else { 0.85 }))
            .collect(),
        "liveFeed" => {
            let (text, width) = drawing::label("LIVE", 0., -21., 8., 700, "#fff", 0.);
            format!(
                r##"<rect x="-65.5" y="-36.5" width="131" height="73" rx="9.5" fill="currentColor" fill-opacity=".14" stroke="currentColor"/><svg x="-12" y="-12" width="24" height="24" viewBox="0 0 24 24">{}</svg><rect x="-57" y="-28" width="{}" height="14" rx="4" fill="#ac3552"/><g transform="translate(-52 0)">{text}</g>"##,
                symbol("play"),
                width + 10.,
            )
        }
        _ => {
            let (text, width) = drawing::label("28", 0., 0., 22., 600, "currentColor", -0.04);
            let (page, line, short) = if rtl { (10., -60., -40.4) } else { (-60., 4., 4.) };
            format!(
                r##"<rect x="{}" y="-28.5" width="49" height="57" rx="11.5" fill="currentColor" fill-opacity=".14" stroke="currentColor"/><g transform="translate({} 0)">{text}</g>{}{}"##,
                page + 0.5,
                page + 25. - width / 2.,
                bar(line, -10.5, 56., 6., 3., 0.35),
                bar(short, 4.5, 36.4, 6., 3., 0.35),
            )
        }
    }
}

/// The flat card with its shadow.
fn card(id: &str, title: &str, rtl: bool) -> String {
    let (fill, ink, accent, tray) = match id {
        "todos" => ("#f3eddc", "#302d25", "#766539", "#e6dec8"),
        "activity" => ("#d0e3d8", "#203a32", "#3d7259", "#b9d3c5"),
        "liveFeed" => ("#302b38", "#f6efff", "#d5b6ed", "#473f51"),
        _ => ("#25375b", "#f0f3ff", "#c3d4ff", "#344b75"),
    };
    // The navy palette keeps its own light; the others get the one of `.ghostCard`.
    let light = if id == "scheduled" {
        let (rx, ry) = (W * std::f32::consts::SQRT_2, H * std::f32::consts::SQRT_2);
        format!(
            r##"<radialGradient id="l" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="translate({W} {H}) scale({rx} {ry})"><stop stop-color="#516c9f" stop-opacity=".208"/><stop offset=".65" stop-color="#516c9f" stop-opacity="0"/></radialGradient>"##
        )
    } else {
        let (sin, cos) = 30f32.to_radians().sin_cos();
        let half = (W * sin + H * cos) / 2.;
        let (dx, dy) = (sin * half, cos * half);
        format!(
            r##"<linearGradient id="l" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}"><stop stop-color="#fff" stop-opacity=".188"/><stop offset=".55" stop-color="#fff" stop-opacity="0"/></linearGradient>"##,
            W / 2. - dx,
            H / 2. - dy,
            W / 2. + dx,
            H / 2. + dy,
        )
    };
    let (mut heading, width) = drawing::label(title, 0., 0., 12., 600, ink, 0.);
    let (icon_x, text_x) = if rtl { (W - 33., W - 41. - width) } else { (17., 41.) };
    heading = format!(r##"<g transform="translate({text_x} 25)">{heading}</g>"##);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{full_w}" height="{full_h}" viewBox="-{ROOM} -{ROOM} {full_w} {full_h}"><defs>{light}<filter id="s" x="-.4" y="-.4" width="1.8" height="1.8"><feGaussianBlur stdDeviation="20"/></filter></defs><rect y="18" width="{W}" height="{H}" rx="22" fill-opacity=".133" filter="url(#s)"/><rect width="{W}" height="{H}" rx="22" fill="{fill}"/><rect width="{W}" height="{H}" rx="22" fill="url(#l)"/><g color="{accent}"><svg x="{icon_x}" y="17" width="16" height="16" viewBox="0 0 24 24">{icon}</svg><rect x="17" y="47" width="198" height="200" rx="12" fill="{tray}"/><g transform="translate(116 147) scale(1.3)">{art}</g></g>{heading}</svg>"##,
        full_w = W + 2. * ROOM,
        full_h = H + 2. * ROOM,
        icon = symbol(id),
        art = art(id, rtl),
    )
}

/// `perspective(900px) rotateY(±28deg) rotateX(3deg)`, seen backwards: the spot of the flat card, measured
/// from its middle, that is drawn at `u`, `v`.
fn unturn(u: f32, v: f32, right: bool) -> (f32, f32) {
    const FAR: f32 = 900.;
    let (sa, ca) = if right { -28f32 } else { 28. }.to_radians().sin_cos();
    let (sb, cb) = 3f32.to_radians().sin_cos();
    let (a, b) = (ca - u * sa / FAR, sb * sa + u * sb * ca / FAR);
    let (c, d) = (-v * sa / FAR, cb + v * sb * ca / FAR);
    let det = a * d - b * c;
    ((u * d - b * v) / det, (a * v - c * u) / det)
}

/// Turns the card and fades it towards the middle of the page.
fn turn(ghost: &Ghost, title: &str, scale: f32, rtl: bool) -> Option<Image> {
    // The nearer half of the card is a little larger than the flat one.
    let detail = scale * 1.15;
    let flat = drawing::draw(&card(ghost.id, title, rtl), ((W + 2. * ROOM) * detail).ceil() as u32)?;
    let texel = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= flat.width as i32 || y >= flat.height as i32 {
            return [0.; 4];
        }
        let at = (y as usize * flat.width as usize + x as usize) * 4;
        let p = &flat.pixels[at..at + 4];
        let a = f32::from(p[3]);
        [f32::from(p[2]) * a, f32::from(p[1]) * a, f32::from(p[0]) * a, a]
    };
    let size = |length: f32| ((length + 2. * MARGIN) * scale).ceil() as u32;
    let picture = image::RgbaImage::from_fn(size(W), size(H), |x, y| {
        let (left, top) = ((x as f32 + 0.5) / scale - MARGIN, (y as f32 + 0.5) / scale - MARGIN);
        let edge = if ghost.right { W - left } else { left } + ghost.inset;
        let shade = 0.55 * ((SIDE - edge) / (SIDE * 0.65)).clamp(0., 1.);
        if shade == 0. {
            return image::Rgba([0; 4]);
        }
        let (fx, fy) = unturn(left - W / 2., top - H / 2., ghost.right);
        let (fx, fy) = ((fx + W / 2. + ROOM) * detail - 0.5, (fy + H / 2. + ROOM) * detail - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (dx, dy) = (fx - x0, fy - y0);
        let mut sum = [0f32; 4];
        for (ox, oy, weight) in
            [(0, 0, (1. - dx) * (1. - dy)), (1, 0, dx * (1. - dy)), (0, 1, (1. - dx) * dy), (1, 1, dx * dy)]
        {
            for (out, part) in sum.iter_mut().zip(texel(x0 as i32 + ox, y0 as i32 + oy)) {
                *out += part * weight;
            }
        }
        let a = sum[3].max(1e-6);
        let byte = |v: f32| v.round().clamp(0., 255.) as u8;
        image::Rgba([byte(sum[0] / a), byte(sum[1] / a), byte(sum[2] / a), byte(sum[3] * shade)])
    });
    Some(Arc::new(RenderImage::new([image::Frame::new(picture)])))
}

impl HomeView {
    /// Whether the page shows `.emptyBoard`.
    pub(super) fn dashboard_is_empty(&self) -> bool {
        self.home_dash.as_ref().is_some_and(|state| state.empty)
    }

    fn prepare_ghosts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_mut() else { return };
        let scale = window.scale_factor();
        let key = (crate::i18n::language(), scale.to_bits());
        if state.ghosts.key == Some(key) {
            return;
        }
        state.ghosts.key = Some(key);
        let titles = GHOSTS.map(|ghost| tr(workspace::title(ghost.id)).to_string());
        let rtl = crate::i18n::rtl();
        let work = cx.background_spawn(async move {
            GHOSTS.iter().zip(&titles).filter_map(|(ghost, title)| turn(ghost, title, scale, rtl)).collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |this, cx| {
            let cards = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(state) = this.home_dash.as_mut().filter(|state| state.ghosts.key == Some(key)) {
                    for old in std::mem::replace(&mut state.ghosts.cards, cards) {
                        let _ = window.drop_image(old);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn dashboard_empty(&mut self, board_width: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let narrow = self.viewport_w <= 520.0;
        let wide = board_width > 1100.0;
        if wide {
            self.prepare_ghosts(window, cx);
        }
        let ghosts = self.home_dash.as_ref().filter(|_| wide).map(|state| {
            let cards = GHOSTS.iter().zip(&state.ghosts.cards).map(|(ghost, image)| {
                let inset = px(ghost.inset - MARGIN);
                gpui::img(image.clone())
                    .absolute()
                    .top(relative(0.5))
                    .mt(px(ghost.top - MARGIN))
                    .w(px(W + 2. * MARGIN))
                    .h(px(H + 2. * MARGIN))
                    .object_fit(gpui::ObjectFit::Fill)
                    .map(|d| if ghost.right { d.right(inset) } else { d.left(inset) })
            });
            paint_fade(div().absolute().inset_0().overflow_hidden().children(cards), false, [0., 0.12, 0.88, 1.])
        });
        div()
            .relative()
            .w_full()
            .flex_grow()
            .flex_shrink_0()
            .p(px(24.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(if narrow { 24.0 } else { 40.0 }))
            .when(narrow, |d| d.flex_col())
            .when(!narrow && crate::i18n::rtl(), |d| d.flex_row_reverse())
            .children(ghosts)
            .child(art::empty_stack())
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .items_start()
                    .when(crate::i18n::rtl(), |d| d.items_end())
                    .when(narrow, |d| d.items_center().text_center())
                    .gap(px(10.0))
                    .child(
                        div()
                            .max_w(px(240.0))
                            .text_size(px(14.0))
                            .line_height(px(22.75))
                            .text_color(Theme::text_secondary())
                            .child(tr("dashboard.empty")),
                    )
                    .child(
                        div()
                            .id("empty-add-widget")
                            .debug_selector(|| "empty-add-widget".to_string())
                            .relative()
                            .flex()
                            .when(crate::i18n::rtl(), |d| d.flex_row_reverse())
                            .items_center()
                            .gap(px(6.0))
                            .h(px(32.0))
                            .px(px(12.0))
                            .rounded(px(9.0))
                            .border_1()
                            .border_color(gpui::rgba(0x88888850))
                            .bg(gpui::rgba(0x8888881c))
                            .hover(|d| d.bg(gpui::rgba(0x88888820)))
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(div().absolute().inset_0().rounded(px(8.0)).bg(linear_gradient(
                                180.,
                                linear_color_stop(gpui::rgba(0xffffff20), 0.),
                                linear_color_stop(gpui::rgba(0xffffff00), 1.),
                            )))
                            .child(icon("icons/lucide-plus.svg", 16.0, Theme::text_primary()))
                            .child(tr("dashboard.addWidget"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(state) = this.home_dash.as_mut() {
                                    if state.saving {
                                        return;
                                    }
                                    state.draft.get_or_insert_with(Vec::new);
                                    state.library = true;
                                }
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_cards_turn_away_from_the_middle_and_fade_towards_it() {
        // The outer edge of a card is nearer, so its flat height covers more of the screen.
        let (_, near) = unturn(-100., 100., false);
        let (_, far) = unturn(100., 100., false);
        assert!(near < far, "{near} {far}");
        let ((a, b), (c, d)) = (unturn(40., 60., false), unturn(-40., 60., true));
        assert!((a + c).abs() < 0.01 && (b - d).abs() < 0.01, "both sides mirror each other");
        for (ghost, title) in GHOSTS.iter().zip(["<Yapılacaklar>", "Arkadaş etkinlikleri", "Akış", "مهام"]) {
            let image = turn(ghost, title, 1., ghost.right).unwrap();
            let bytes = image.as_bytes(0).unwrap();
            let alpha = |x: usize, y: usize| bytes[(y * (W + 2. * MARGIN) as usize + x) * 4 + 3];
            let middle = (MARGIN + H / 2.) as usize;
            let (outer, inner) = (MARGIN as usize + 24, (MARGIN + W) as usize - 40);
            let (outer, inner) = if ghost.right { (inner + 16, outer) } else { (outer, inner) };
            assert!(alpha(outer, middle) > alpha(inner, middle), "{}", ghost.id);
            assert!(alpha(outer, middle) >= 135, "{} was not drawn", ghost.id);
        }
    }
}
