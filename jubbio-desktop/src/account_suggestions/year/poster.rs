//! The drawn parts of the year story (home/year/StoryFrame.tsx + year.module.css): the tilted photo,
//! calendar and ticket, the contours behind them and the horizon of the finale.
//!
//! Tilted text and pictures are rasterized; everything that moves on its own is a separate drawing. One unit is `1cqw`, a hundredth of the
//! story's width, which keeps every number here equal to the one in the stylesheet. Nothing in this
//! file knows about the application, and account text is escaped before it enters the document.
use resvg::{tiny_skia, usvg};
use std::{
    fmt::Write,
    sync::{Arc, LazyLock},
};

/// A frame's side padding, so a full-width block is `100 - 2 * PAD` wide.
pub const PAD: f32 = 6.2;
pub const BLOCK: f32 = 100. - 2. * PAD;
const MID: f32 = BLOCK / 2.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    pub paper: u32,
    pub ink: u32,
    pub pop: u32,
    pub cool: u32,
    pub glow: u32,
    pub other: u32,
}

/// A drawing `100` wide that hangs `top` units below its block's upper edge.
pub struct Sheet {
    pub svg: String,
    pub top: f32,
    pub height: f32,
    portrait: Option<Frame>,
    /// Share of the full resolution. Wide glows need less and cost far more.
    pub detail: f32,
}

/// Where the account's own picture goes. It is composited after the SVG, tilted with its card.
#[derive(Clone, Copy)]
struct Frame {
    x: f32,
    y: f32,
    side: f32,
    radius: f32,
    tilt: f32,
    pivot: (f32, f32),
}

/// Straight BGRA, as GPUI keeps its images.
pub struct Portrait {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

static OPTIONS: LazyLock<usvg::Options<'static>> = LazyLock::new(|| {
    let mut fonts = usvg::fontdb::Database::new();
    // Names may use any script. Inter comes last in the search only for glyphs it lacks.
    fonts.load_system_fonts();
    for face in [
        include_bytes!("../../../assets/fonts/inter/static/Inter-SemiBold.ttf").as_slice(),
        include_bytes!("../../../assets/fonts/inter/static/Inter-Bold.ttf").as_slice(),
        include_bytes!("../../../assets/fonts/inter/static/Inter-ExtraBold.ttf").as_slice(),
        include_bytes!("../../../assets/fonts/inter/static/Inter-Black.ttf").as_slice(),
    ] {
        fonts.load_font_data(face.to_vec());
    }
    let mut options = usvg::Options {
        font_family: "Inter".into(),
        fontdb: Arc::new(fonts),
        ..Default::default()
    };
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    options
});

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[derive(Clone, Copy)]
struct Ink<'a> {
    size: f32,
    weight: u16,
    fill: &'a str,
    anchor: &'a str,
    spacing: f32,
}

/// One line of text centred vertically on `y`, like a CSS line box.
fn write(text: &str, x: f32, y: f32, ink: Ink) -> String {
    format!(
        r##"<text x="{x:.3}" y="{:.3}" font-family="Inter" font-size="{:.3}" font-weight="{}" fill="{}" text-anchor="{}" letter-spacing="{:.4}">{}</text>"##,
        y + ink.size * 0.3637,
        ink.size,
        ink.weight,
        ink.fill,
        ink.anchor,
        ink.size * ink.spacing,
        escape(text),
    )
}

fn document(x: f32, y: f32, w: f32, h: f32, body: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w:.3}" height="{h:.3}" viewBox="{x:.3} {y:.3} {w:.3} {h:.3}">{body}</svg>"##
    )
}

/// The advance of a line in units.
fn measure(text: &str, ink: Ink) -> f32 {
    // Bounding boxes ignore outer spaces, which is what wrapping wants.
    let svg = document(0., 0., 1000., 100., &write(text, 100., 50., Ink { anchor: "start", ..ink }));
    usvg::Tree::from_str(&svg, &OPTIONS).map_or(0., |tree| tree.root().bounding_box().width())
}

/// A line for other drawings that starts at `x` and is centred on `y`, with its width.
pub fn label(text: &str, x: f32, y: f32, size: f32, weight: u16, fill: &str, spacing: f32) -> (String, f32) {
    let ink = Ink { size, weight, fill, anchor: "start", spacing };
    (write(text, x, y, ink), measure(text, ink))
}

/// `text-overflow: ellipsis`.
fn fit(text: &str, ink: Ink, width: f32) -> String {
    if measure(text, ink) <= width {
        return text.to_owned();
    }
    let letters: Vec<char> = text.chars().collect();
    let (mut low, mut high) = (0, letters.len());
    while low < high {
        let mid = (low + high).div_ceil(2);
        let cut: String = letters[..mid].iter().collect();
        if measure(&format!("{}…", cut.trim_end()), ink) <= width {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let cut: String = letters[..low].iter().collect();
    format!("{}…", cut.trim_end())
}

/// `text-wrap: balance`: the fewest lines that fit, then the narrowest widest line.
fn balance(text: &str, ink: Ink, width: f32) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let wrap = |limit: f32| {
        let mut lines: Vec<String> = Vec::new();
        for word in &words {
            if let Some(line) = lines.last_mut() {
                let joined = format!("{line} {word}");
                if measure(&joined, ink) <= limit {
                    *line = joined;
                    continue;
                }
            }
            lines.push((*word).to_owned());
        }
        lines
    };
    let widest = wrap(width);
    if widest.len() < 2 {
        return widest;
    }
    let (mut low, mut high, mut best) = (width / widest.len() as f32 * 0.7, width, widest);
    for _ in 0..5 {
        let mid = (low + high) / 2.;
        let lines = wrap(mid);
        if lines.len() <= best.len() && lines.iter().all(|line| measure(line, ink) <= width) {
            best = lines;
            high = mid;
        } else {
            low = mid;
        }
    }
    best
}

fn trace(seed: u32, months: [u64; 12]) -> String {
    let highest = (*months.iter().max().unwrap()).max(1) as f64;
    let points: [(f64, f64); 12] = std::array::from_fn(|i| {
        let angle = (i as f64 - 3.) * std::f64::consts::PI / 6.;
        let radius = 104.
            + 34. * (months[i] as f64 / highest).sqrt()
            + 12. * (angle * 3. + (seed % 71) as f64).sin()
            + 7. * (angle * 5. + (seed % 19) as f64).cos();
        (radius * angle.cos(), radius * angle.sin())
    });
    let midpoint = |i: usize| {
        let (a, b) = (points[i], points[(i + 1) % 12]);
        format!("{:.1} {:.1}", (a.0 + b.0) / 2., (a.1 + b.1) / 2.)
    };
    let mut path = format!("M{}", midpoint(11));
    for (i, (x, y)) in points.into_iter().enumerate() {
        let _ = write!(path, "Q{x:.1} {y:.1} {}", midpoint(i));
    }
    path.push('Z');
    path
}

/// The rings in their own 360-unit box around the origin.
fn rings(seed: u32, months: [u64; 12], t: Tones) -> String {
    let mut svg = format!(
        r##"<defs><path id="line" d="{}"/><linearGradient id="color" x1="0" y1=".23" x2="1" y2=".75">
        <stop stop-color="#{:06x}"/><stop offset=".29" stop-color="#{:06x}"/><stop offset=".54" stop-color="#{:06x}"/>
        <stop offset=".73" stop-color="#{:06x}"/><stop offset="1" stop-color="#{:06x}"/></linearGradient></defs>
        <g fill="none" stroke="url(#color)" transform="rotate({})">"##,
        trace(seed, months),
        t.pop,
        t.cool,
        t.glow,
        t.other,
        t.pop,
        seed % 120
    );
    for i in 0..27 {
        let n = i as f64;
        let ridge = (1. + (n * 0.61).cos()) * 0.5;
        let _ = write!(
            svg,
            r##"<use xlink:href="#line" transform="rotate({:.2}) scale({:.2})" stroke-width="{:.3}" stroke-opacity="{:.3}"/>"##,
            n * 0.68,
            0.43 + n * 0.04,
            0.95 + ridge * 4.1,
            0.32 + ridge * 0.68
        );
    }
    svg.push_str("</g>");
    svg
}

/// How much larger than the 360-unit view box the drawn picture of the outermost ring can be.
pub const RING_ROOM: f32 = 1.3;
/// The same without monthly peaks, as in the banner.
pub const CALM_ROOM: f32 = 384. / 360.;

/// The rings of the banner and the Seyir launcher.
pub fn ring(seed: u32, t: Tones) -> String {
    // The web lets the outer ring overflow its 360-unit view box; keep room for it.
    let half = 180. * CALM_ROOM;
    document(-half, -half, half * 2., half * 2., &rings(seed, [0; 12], t))
}

pub struct Rings {
    pub seed: u32,
    pub months: [u64; 12],
    pub tones: Tones,
}

impl Rings {
    /// The rings alone, `width * RING_ROOM` units on a side. They turn behind a fade that does not.
    pub fn turning(&self, width: f32) -> Sheet {
        let half = 180. * RING_ROOM;
        Sheet {
            svg: document(-half, -half, half * 2., half * 2., &rings(self.seed, self.months, self.tones)),
            top: 0.,
            height: width * RING_ROOM,
            portrait: None,
            detail: 0.8,
        }
    }

    fn sheet(body: String, top: f32, height: f32, portrait: Option<Frame>) -> Sheet {
        Sheet {
            svg: document(-PAD, top, 100., height, &body),
            top,
            height,
            portrait,
            detail: 1.,
        }
    }

    pub fn cover(year: &str) -> Sheet {
        let ink = |fill| Ink {
            size: 31.6,
            weight: 900,
            fill,
            anchor: "middle",
            spacing: -0.033,
        };
        let line = |fill, y: f32| write(year, -1.6, y, ink(fill));
        let body = format!(
            r##"<filter id="soft" x="-30%" y="-60%" width="160%" height="240%"><feGaussianBlur stdDeviation="3.5"/></filter>
            <g transform="translate({MID} 28.2) rotate(-7) scale(1.05 1)"><g filter="url(#soft)">{}</g>{}{}{}</g>"##,
            line("#10072d", 3.),
            line("#53409d", 1.7),
            line("#b7a3e0", 0.9),
            line("#fffdf8", 0.),
        );
        Self::sheet(body, -12., 86., None)
    }

    pub fn photo(name: &str, initial: &str) -> Sheet {
        const TOP: f32 = 2.3;
        let left = MID - 26.;
        let (x, y) = (left + 2.6, TOP + 2.6);
        let caption = Ink {
            size: 5.,
            weight: 700,
            fill: "#2b144c",
            anchor: "middle",
            spacing: -0.04,
        };
        let letter = Ink {
            size: 23.,
            weight: 900,
            fill: "#fff",
            spacing: 0.,
            ..caption
        };
        let body = format!(
            r##"<filter id="soft" x="-40%" y="-40%" width="180%" height="180%"><feGaussianBlur stdDeviation="4"/></filter>
            <g transform="rotate(-7 {MID} 33.5)">
            <rect x="{left}" y="{}" width="52" height="62.4" rx="2" fill="#341776" fill-opacity=".333" filter="url(#soft)"/>
            <rect x="{left}" y="{}" width="52" height="62.4" rx="2" fill="#cdb6ea"/>
            <rect x="{left}" y="{TOP}" width="52" height="62.4" rx="2" fill="#fffdf5"/>
            <rect x="{x}" y="{y}" width="46.8" height="46.8" rx="1" fill="#27214c"/>{}{}"##,
            TOP + 2.8,
            TOP + 0.6,
            write(initial, MID, y + 23.4, letter),
            write(&fit(name, caption, 46.8), MID, y + 46.8 + 6., caption),
        );
        // The tape lies over the photo, so a real picture is composited below it.
        let tape = format!(
            r##"<rect x="{}" y="{}" width="23" height="7" fill="#eaff83" fill-opacity=".871" transform="rotate(-6 {} {})"/></g>"##,
            left + 13.52,
            TOP - 2.7,
            left + 25.02,
            TOP + 0.8
        );
        Self::sheet(
            body + &tape,
            -26.,
            119.,
            Some(Frame {
                x,
                y,
                side: 46.8,
                radius: 1.,
                tilt: -7.,
                pivot: (MID, 33.5),
            }),
        )
    }

    pub fn calendar(month: &str, day: &str, weekday: &str) -> Sheet {
        const TOP: f32 = 6.5;
        const HEIGHT: f32 = 51.;
        let left = MID - 26.5;
        let small = Ink {
            size: 5.1,
            weight: 700,
            fill: "#230d31",
            anchor: "middle",
            spacing: 0.,
        };
        let ring = |x: f32| {
            format!(
                r##"<rect x="{x}" y="{}" width="3.5" height="8" rx="1.75" fill="#a13232"/><rect x="{x}" y="{}" width="3.5" height="8" rx="1.75" fill="url(#metal)"/>"##,
                TOP - 3.1,
                TOP - 4.
            )
        };
        let sheet = |y: f32, fill: &str| {
            format!(r##"<rect x="{left}" y="{y}" width="53" height="{HEIGHT}" rx="4" fill="{fill}"/>"##)
        };
        let body = format!(
            r##"<filter id="soft" x="-40%" y="-40%" width="180%" height="190%"><feGaussianBlur stdDeviation="4"/></filter>
            <linearGradient id="metal"><stop stop-color="#45355e"/><stop offset=".38" stop-color="#e1dcfc"/><stop offset="1" stop-color="#604789"/></linearGradient>
            <g transform="rotate(7 {MID} 32)"><g filter="url(#soft)" opacity=".569">{}</g>{}{}{}
            <path d="M{left} {}v-9.165a4 4 0 0 1 4-4h45a4 4 0 0 1 4 4v9.165z" fill="#ff6644"/>{}{}{}{}{}</g>"##,
            sheet(TOP + 4.5, "#2b0f71"),
            sheet(TOP + 2.4, "#997bc5"),
            sheet(TOP + 1.3, "#d5c5ed"),
            sheet(TOP, "#fffdf0"),
            TOP + 13.165,
            write(&fit(month, small, 49.), MID, TOP + 5.3 + 2.93, small),
            write(
                day,
                MID - 0.7,
                TOP + 13.165 + 14.79,
                Ink {
                    size: 29.,
                    weight: 900,
                    fill: "#231b46",
                    spacing: -0.05,
                    ..small
                }
            ),
            write(
                weekday,
                MID,
                TOP + 13.165 + 29.58 + 2.65,
                Ink {
                    size: 4.6,
                    fill: "#231b46",
                    ..small
                }
            ),
            ring(left + 9.01),
            ring(left + 53. - 9.01 - 3.5),
        );
        Self::sheet(body, -22., 108., None)
    }

    /// The caption decides the ticket's height. The digits of the count land one by one, so they are apart.
    pub fn ticket(year: &str, count: &str, caption: &str, name: &str, initial: &str, rtl: bool) -> Ticket {
        let head = Ink {
            size: 4.,
            weight: 700,
            fill: "#fcf7ff",
            anchor: "start",
            spacing: 0.,
        };
        let title = Ink {
            size: 5.75,
            weight: 800,
            anchor: "middle",
            spacing: -0.035,
            ..head
        };
        let who = Ink {
            size: 5.,
            spacing: -0.04,
            ..head
        };
        let lines = balance(caption, title, 66.);
        let digits = count.chars().count().max(1) as f32;
        let big = (100. / digits).min(35.);
        let left = MID - 39.;
        let (start, end) = (left + 6., left + 72.);
        let rule = 5. + 5. + 3.5;
        let number = rule + 0.2 + 5.;
        let label = number + big * 0.91 + 3.;
        let holes = label + lines.len() as f32 * 6.009 + 5.;
        let person = holes + 0.65 + 5.;
        let code = person + 10. + 4.;
        let height = code + 9. + 5.;
        // Mirrored in right-to-left layouts, like the flex rows of the web.
        let flip = |x: f32| if rtl { start + end - x } else { x };
        let side = |far: bool| if far != rtl { "end" } else { "start" };
        let brand = measure("Jubbio", head);
        let icon = flip(start + brand + 3.5) - 2.5;
        let mut body = format!(
            r##"<filter id="soft" x="-40%" y="-40%" width="180%" height="180%"><feGaussianBlur stdDeviation="5"/></filter>
            <g transform="rotate(-6 {MID} {})">
            <rect x="{left}" y="5" width="78" height="{height}" rx="4" fill="#541341" fill-opacity=".47" filter="url(#soft)"/>
            <rect x="{left}" y="1" width="78" height="{height}" rx="4" fill="#6444a6"/>
            <rect x="{left}" y="0" width="78" height="{height}" rx="4" fill="#271855"/>
            {}{}
            <g fill="#fcf7ff" transform="translate({icon} 5) scale(.20833)">{TICKET}</g>
            <rect x="{start}" y="{rule}" width="66" height=".2" fill="#fff" fill-opacity=".333"/>"##,
            height / 2.,
            write("Jubbio", flip(start), 7.5, Ink { anchor: side(false), ..head }),
            write(year, flip(end), 7.5, Ink { anchor: side(true), ..head }),
        );
        for (i, line) in lines.iter().enumerate() {
            body += &write(line, MID, label + 3. + i as f32 * 6.009, title);
        }
        let _ = write!(
            body,
            r##"<path d="M{} {}h76" stroke="#ffd7ed" stroke-opacity=".533" stroke-width=".65" stroke-dasharray="1.3 .65"/>
            <circle cx="{}" cy="{}" r="5" fill="#27214c"/>{}{}<g fill="#fff">"##,
            left + 1.,
            holes + 0.325,
            flip(start + 5.),
            person + 5.,
            write(
                initial,
                flip(start + 5.),
                person + 5.,
                Ink {
                    weight: 900,
                    fill: "#fff",
                    anchor: "middle",
                    spacing: 0.,
                    ..who
                }
            ),
            write(
                &fit(name, who, 53.2),
                flip(start + 12.8),
                person + 5.,
                Ink {
                    anchor: side(false),
                    ..who
                }
            ),
        );
        let mut x = 0.;
        while x < 66. {
            for (from, to) in [(0., 0.4), (1.1, 2.7), (3.2, 4.1)] {
                let (a, b) = (x + from, f32::min(x + to, 66.));
                if a < b {
                    let _ = write!(
                        body,
                        r##"<rect x="{:.3}" y="{code}" width="{:.3}" height="9"/>"##,
                        start + a,
                        b - a
                    );
                }
            }
            x += 5.3;
        }
        body.push_str("</g></g>");
        let reach = 160. * 0.42;
        let frame = Frame {
            x: flip(start + 5.) - 5.,
            y: person,
            side: 10.,
            radius: 5.,
            tilt: -6.,
            pivot: (MID, height / 2.),
        };
        let ink = Ink {
            size: big,
            weight: 900,
            fill: "#ffb3bc",
            spacing: -0.03,
            ..title
        };
        let (top, tall) = (number - 6., big * 0.91 + 12.);
        let digits = (0..count.chars().count())
            .map(|shown| {
                // The whole number is set every time, so each digit keeps its exact place.
                let text: String = count
                    .chars()
                    .enumerate()
                    .map(|(i, c)| {
                        let part = escape(&c.to_string());
                        if i == shown { part } else { format!(r##"<tspan fill-opacity="0">{part}</tspan>"##) }
                    })
                    .collect();
                let line = write("\u{1}", MID - big * 0.03, number + big * 0.455, ink).replacen("> <", &format!(">{text}<"), 1);
                let body = format!(r##"<g transform="rotate(-6 {MID} {})">{line}</g>"##, height / 2.);
                Self::sheet(body, top, tall, None)
            })
            .collect();
        Ticket {
            sheet: Self::sheet(body, height / 2. - reach, reach * 2., Some(frame)),
            height,
            digits,
            pivot: number + big * 0.91 * 0.8,
        }
    }
}

pub struct Ticket {
    pub sheet: Sheet,
    pub height: f32,
    pub digits: Vec<Sheet>,
    /// Where the digits turn, before the ticket's tilt.
    pub pivot: f32,
}

const TICKET: &str = r##"<path fill-rule="evenodd" d="M14.0137 17L14.0079 19.0029C14.0065 19.4731 14.0058 19.7081 13.8591 19.8541C13.7124 20 13.4767 20 13.0054 20H9.99502C6.21438 20 4.32407 20 3.14958 18.8284C2.34091 18.0218 2.08903 16.8766 2.01058 15.0105C1.99502 14.6405 1.98724 14.4554 2.05634 14.332C2.12545 14.2085 2.40133 14.0545 2.95308 13.7463C3.56586 13.4041 3.98007 12.7503 3.98007 12C3.98007 11.2497 3.56586 10.5959 2.95308 10.2537C2.40133 9.94554 2.12545 9.79147 2.05634 9.66802C1.98724 9.54458 1.99502 9.35954 2.01058 8.98947C2.08903 7.12339 2.34091 5.97823 3.14958 5.17157C4.32407 4 6.21439 4 9.99502 4H13.5052C13.7814 4 14.0056 4.22298 14.0064 4.49855L14.0137 7C14.0137 7.55228 14.4625 8 15.0162 8L15.0162 10C14.4625 10 14.0137 10.4477 14.0137 11V13C14.0137 13.5523 14.4625 14 15.0162 14V16C14.4625 16 14.0137 16.4477 14.0137 17Z"/><path d="M15.0166 15.9998C15.5703 15.9998 16.0191 16.4475 16.0191 16.9998V18.9763C16.0191 19.4578 16.0191 19.6986 16.1735 19.8462C16.3279 19.9939 16.5641 19.9839 17.0366 19.9639C18.8995 19.885 20.0441 19.633 20.8508 18.8282C21.6595 18.0216 21.9114 16.8764 21.9898 15.0104C22.0054 14.6403 22.0132 14.4552 21.9441 14.3318C21.875 14.2083 21.5991 14.0543 21.0473 13.7462C20.4346 13.404 20.0203 12.7501 20.0203 11.9998C20.0203 11.2495 20.4346 10.5957 21.0473 10.2535C21.5991 9.94536 21.875 9.7913 21.9441 9.66785C22.0132 9.5444 22.0054 9.35936 21.9898 8.98929C21.9114 7.12321 21.6595 5.97805 20.8508 5.17139C19.9731 4.29586 18.6956 4.07463 16.5282 4.01872C16.2486 4.01151 16.0191 4.237 16.0191 4.516V6.99982C16.0191 7.55211 15.5703 7.99982 15.0166 7.99982L15.0166 9.99982C15.5703 9.99982 16.0191 10.4475 16.0191 10.9998V12.9998C16.0191 13.5521 15.5703 13.9998 15.0166 13.9998V15.9998Z" opacity=".5"/>"##;

/// The glow and the planet under the finale's number. Their block is `100 x 70` and ends with the number's padding.
pub fn horizon(paper: u32) -> [Sheet; 2] {
    let planet = r##"<ellipse cx="50" cy="106.75" rx="88.5" ry="36.75""##;
    let aura = |id: &str, x: f32, y: f32, rx: f32, ry: f32, stops: &str| {
        format!(
            r##"<radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="translate({x} {y}) scale({rx} {ry})">{stops}</radialGradient>"##
        )
    };
    let sky = format!(
        r##"<defs>{}{}{}
        <linearGradient id="end" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1="0" y2="81"><stop offset=".86" stop-color="#fff"/><stop offset="1" stop-color="#fff" stop-opacity="0"/></linearGradient>
        <mask id="sky" maskUnits="userSpaceOnUse" x="0" y="0" width="100" height="81"><rect width="100" height="81" fill="url(#end)"/></mask></defs>
        <g mask="url(#sky)"><rect width="100" height="81" fill="url(#blue)"/><rect width="100" height="81" fill="url(#pink)"/><rect width="100" height="81" fill="url(#violet)"/></g>"##,
        aura(
            "violet",
            51.,
            73.7,
            75.,
            27.5,
            r##"<stop stop-color="#9674ff"/><stop offset=".44" stop-color="#6436e4" stop-opacity=".682"/><stop offset="1" stop-color="#6436e4" stop-opacity="0"/>"##
        ),
        aura(
            "pink",
            87.,
            74.5,
            51.,
            42.1,
            r##"<stop stop-color="#f68bce" stop-opacity=".467"/><stop offset="1" stop-color="#f68bce" stop-opacity="0"/>"##
        ),
        aura(
            "blue",
            6.,
            68.9,
            55.,
            43.7,
            r##"<stop stop-color="#4f84fd" stop-opacity=".667"/><stop offset="1" stop-color="#4f84fd" stop-opacity="0"/>"##
        ),
    );
    let body = format!(
        r##"<defs><linearGradient id="ground" gradientUnits="userSpaceOnUse" x1="0" x2="0" y1="70" y2="143.5"><stop stop-color="#21164a"/><stop offset=".26" stop-color="#{paper:06x}"/></linearGradient>
        <filter id="near" x="-20%" y="-40%" width="140%" height="180%"><feGaussianBlur stdDeviation="1.5"/></filter>
        <filter id="far" x="-30%" y="-80%" width="160%" height="260%"><feGaussianBlur stdDeviation="5.5"/></filter>
        <clipPath id="cut"><rect x="0" y="0" width="100" height="131.5"/></clipPath>
        <clipPath id="inside">{planet}/></clipPath></defs>
        <g clip-path="url(#cut)">
        <g transform="translate(0 -1)" filter="url(#far)">{planet} fill="#7859ff"/></g>
        <g transform="translate(0 -1)" filter="url(#near)">{planet} fill="#c59eff"/></g>
        {planet} fill="url(#ground)"/>
        <g clip-path="url(#inside)"><g filter="url(#near)">{planet} fill="none" stroke="#8669fa" stroke-opacity=".6" stroke-width="2"/></g></g>
        <ellipse cx="50" cy="106.75" rx="88.3" ry="36.525" fill="none" stroke="#e7dcff" stroke-width=".45"/></g>"##,
    );
    [sky, body].map(|body| Sheet {
        svg: document(0., 0., 100., 131.5, &body),
        top: 0.,
        height: 131.5,
        portrait: None,
        detail: 0.6,
    })
}

/// `.story::before`: the soft light behind every scene. `height` is the story's height in units.
pub fn light(glow: u32, height: f32) -> Sheet {
    let body = format!(
        r##"<radialGradient id="g" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="1" gradientTransform="translate(50 {}) scale(38.18 {})">
        <stop stop-color="#{glow:06x}" stop-opacity=".35"/><stop offset="1" stop-color="#{glow:06x}" stop-opacity="0"/></radialGradient>
        <rect width="100" height="{height}" fill="url(#g)"/>"##,
        height * 0.36,
        height * 0.4888
    );
    Sheet {
        svg: document(0., 0., 100., height, &body),
        top: 0.,
        height,
        portrait: None,
        detail: 0.25,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emblem {
    Chat,
    /// The second, violet bubble of the messages scene.
    Reply,
    Heart,
    Coin,
}

const FACE: &str = r##"<g fill="#19152c"><rect x="72" y="77" width="18" height="40" rx="9"/>
    <rect x="136" y="77" width="18" height="40" rx="9"/>
    <path d="M95 123Q113 141 131 123" fill="none" stroke="#19152c" stroke-linecap="round" stroke-width="9"/></g>"##;

fn artwork(kind: Emblem, face_shown: bool) -> String {
    let (light, face, tint, shade) = match kind {
        Emblem::Chat => ("#faffbf", "#d5ff53", "#9bf106", "#218743"),
        Emblem::Reply => ("#efe3ff", "#c1afff", "#8c6aff", "#4924ae"),
        Emblem::Heart => ("#fff3ef", "#ff8f95", "#ff2356", "#ad063b"),
        Emblem::Coin => ("#fffcd0", "#ffe36a", "#ffae22", "#b04d09"),
    };
    let (shape, detail) = match kind {
        Emblem::Chat | Emblem::Reply => {
            let face = if face_shown { FACE } else { "" };
            (
                "M19 99C19 49 59 17 117 17C177 17 213 53 209 103C205 154 162 183 111 183L76 205Q57 216 59 195L62 172C34 157 17 130 19 99Z",
                format!(
                    r##"<path d="M31 98Q34 32 114 25Q181 23 198 83Q105 51 31 98" fill="url(#shine)"/>
                    {face}
                    <path d="M39 71Q50 48 77 39" stroke="white" stroke-width="7" stroke-linecap="round" fill="none"/>"##
                ),
            )
        }
        Emblem::Heart => (
            "M112 203C92 202 23 145 16 92C5 19 83 1 112 49C145 0 219 21 208 93C200 146 131 204 112 203Z",
            r##"<path d="M24 96C14 39 73 12 102 56Q63 54 24 96M123 53C163 2 211 53 198 93Q174 56 123 53" fill="url(#shine)"/>
            <path d="M35 68Q43 44 64 44" stroke="white" stroke-width="8" stroke-linecap="round" fill="none"/>
            <path d="M183 124Q167 157 125 180" stroke="#ffe2ed" stroke-width="5" stroke-linecap="round" fill="none" opacity=".64"/>"##
                .to_owned(),
        ),
        Emblem::Coin => (
            "M112 16a94 94 0 1 1 0 188a94 94 0 1 1 0-188",
            r##"<circle cx="112" cy="110" r="74" fill="none" stroke="#b04d09" stroke-width="6"/>
            <circle cx="112" cy="113" r="74" fill="none" stroke="#fffcd0" stroke-width="4"/>
            <path d="M100 61H151V123C151 172 75 175 71 124L96 120C98 144 124 143 124 122V84H100Z" fill="#8d3d09" transform="translate(0 5)"/>
            <path d="M100 61H151V123C151 172 75 175 71 124L96 120C98 144 124 143 124 122V84H100Z" fill="#fff6af"/>
            <path d="M28 107C29 25 143 -5 184 67L45 152Z" fill="url(#shine)" opacity=".7"/>"##
                .to_owned(),
        ),
    };
    format!(
        r##"<defs><radialGradient id="depth" cx=".36" cy=".27" r=".78">
        <stop stop-color="{light}"/><stop offset=".36" stop-color="{face}"/>
        <stop offset=".68" stop-color="{tint}"/><stop offset=".86" stop-color="{shade}"/>
        <stop offset=".954" stop-color="{tint}"/><stop offset="1" stop-color="{light}"/>
        </radialGradient><linearGradient id="edge" x1=".05" y1="0" x2=".95" y2="1">
        <stop stop-color="white"/><stop offset=".28" stop-color="{light}"/><stop offset=".6" stop-color="{shade}"/><stop offset=".94" stop-color="{face}"/>
        </linearGradient><linearGradient id="shine" x1="0" y1="0" x2=".1" y2="1">
        <stop stop-color="white" stop-opacity=".84"/><stop offset="1" stop-color="white" stop-opacity="0"/>
        </linearGradient></defs>
        <path d="{shape}" fill="{shade}" transform="translate(0 7)"/>
        <path d="{shape}" fill="url(#depth)" stroke="url(#edge)" stroke-width="3"/>{detail}"##
    )
}

/// The tilted emblem of the banner. The turn needs an eighth more room on each side.
pub fn stamp(kind: Emblem, tilt: f32) -> String {
    document(
        -140.,
        -140.,
        280.,
        280.,
        &format!(
            r##"<g transform="rotate({tilt}) translate(-112 -112)">{}</g>"##,
            artwork(kind, true)
        ),
    )
}

/// Room for the drop shadow on every side of an emblem, in units.
pub const SHADOW: f32 = 9.;

/// An upright emblem `width` units wide with its drop shadow, and the face that blinks on top of it.
pub fn floating(kind: Emblem, width: f32) -> (Sheet, Option<Sheet>) {
    let side = width + 2. * SHADOW;
    let half = width / 2.;
    let unit = width / 224.;
    let sheet = |body: &str| Sheet {
        svg: document(
            -side / 2.,
            -side / 2.,
            side,
            side,
            &format!(r##"<g transform="translate(-{half} -{half}) scale({unit})">{body}</g>"##),
        ),
        top: 0.,
        height: side,
        portrait: None,
        detail: 1.,
    };
    let body = format!(
        r##"<defs><filter id="drop" x="-60%" y="-60%" width="220%" height="240%"><feDropShadow dx="0" dy="{:.3}" stdDeviation="{:.3}" flood-color="#0d051c" flood-opacity=".333"/></filter></defs><g filter="url(#drop)">{}</g>"##,
        3. / unit,
        2. / unit,
        artwork(kind, false)
    );
    (sheet(&body), matches!(kind, Emblem::Chat | Emblem::Reply).then(|| sheet(FACE)))
}

/// Room around a sparkle, so that its points keep soft edges while it turns.
pub const GLINT: f32 = 1.2;

/// One four-pointed sparkle, as the clip path of the web.
pub fn sparkle(color: u32) -> String {
    document(
        -10.,
        -10.,
        100. * GLINT,
        100. * GLINT,
        &format!(
            r##"<path fill="#{color:06x}" d="M50 0L59 32L65 40L100 50L66 60L59 68L50 100L41 68L34 60L0 50L34 40L41 32Z"/>"##
        ),
    )
}

/// Straight RGBA, ready for an image element.
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

fn render(svg: &str, width: f32) -> Option<(tiny_skia::Pixmap, f32)> {
    paint(&usvg::Tree::from_str(svg, &OPTIONS).ok()?, width)
}

fn paint(tree: &usvg::Tree, width: f32) -> Option<(tiny_skia::Pixmap, f32)> {
    let scale = width / tree.size().width();
    let height = (tree.size().height() * scale).ceil() as u32;
    let mut canvas = tiny_skia::Pixmap::new(width.ceil() as u32, height)?;
    resvg::render(tree, tiny_skia::Transform::from_scale(scale, scale), &mut canvas.as_mut());
    Some((canvas, scale))
}

fn straight(canvas: tiny_skia::Pixmap) -> Raster {
    let (width, height) = (canvas.width(), canvas.height());
    let pixels = canvas
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Raster { width, height, pixels }
}

pub fn draw(svg: &str, width: u32) -> Option<Raster> {
    render(svg, width as f32).map(|(canvas, _)| straight(canvas))
}

impl Sheet {
    /// `scale` is the number of screen pixels in one unit.
    pub fn draw(&self, scale: f32, picture: Option<&Portrait>) -> Option<Raster> {
        let tree = usvg::Tree::from_str(&self.svg, &OPTIONS).ok()?;
        let (mut canvas, scale) = paint(&tree, tree.size().width() * scale * self.detail)?;
        if let (Some(frame), Some(picture)) = (self.portrait, picture) {
            self.place(&mut canvas, scale, frame, picture);
        }
        Some(straight(canvas))
    }

    /// `object-fit: cover` inside the frame, under whatever overlaps it.
    fn place(&self, canvas: &mut tiny_skia::Pixmap, scale: f32, frame: Frame, picture: &Portrait) -> Option<()> {
        let mut source = tiny_skia::Pixmap::new(picture.width, picture.height)?;
        for (out, p) in source.pixels_mut().iter_mut().zip(picture.pixels.chunks_exact(4)) {
            *out = tiny_skia::ColorU8::from_rgba(p[2], p[1], p[0], p[3]).premultiply();
        }
        let fit = frame.side / (picture.width.min(picture.height)) as f32;
        let offset = (
            frame.x + (frame.side - picture.width as f32 * fit) / 2.,
            frame.y + (frame.side - picture.height as f32 * fit) / 2.,
        );
        let turn = tiny_skia::Transform::from_rotate_at(frame.tilt, frame.pivot.0, frame.pivot.1)
            .post_translate(PAD, -self.top)
            .post_scale(scale, scale);
        let r = frame.radius;
        let (x, y, s) = (frame.x, frame.y, frame.side);
        // The usual circle approximation; it also rounds the avatar completely when r is half the side.
        let k = r * 0.4477;
        let mut path = tiny_skia::PathBuilder::new();
        path.move_to(x + r, y);
        path.line_to(x + s - r, y);
        path.cubic_to(x + s - k, y, x + s, y + k, x + s, y + r);
        path.line_to(x + s, y + s - r);
        path.cubic_to(x + s, y + s - k, x + s - k, y + s, x + s - r, y + s);
        path.line_to(x + r, y + s);
        path.cubic_to(x + k, y + s, x, y + s - k, x, y + s - r);
        path.line_to(x, y + r);
        path.cubic_to(x, y + k, x + k, y, x + r, y);
        path.close();
        let paint = tiny_skia::Paint {
            shader: tiny_skia::Pattern::new(
                source.as_ref(),
                tiny_skia::SpreadMode::Pad,
                tiny_skia::FilterQuality::Bicubic,
                1.,
                tiny_skia::Transform::from_scale(fit, fit).post_translate(offset.0, offset.1),
            ),
            anti_alias: true,
            ..Default::default()
        };
        canvas.fill_path(&path.finish()?, &paint, tiny_skia::FillRule::Winding, turn, None);
        Some(())
    }
}
