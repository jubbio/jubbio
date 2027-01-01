//! The layout of home/year/StoryFrame.tsx. Every length is in hundredths of the story's width (`cqw`).
use super::{
    art::{Deal, Drawings, Float, Halo, Spark},
    motion,
    poster::{Tones, BLOCK, GLINT, PAD, SHADOW},
    *,
};
use crate::ui::action_icons;
use chrono::Datelike;
use gpui::{linear_color_stop, linear_gradient, paint_fade, paint_motion, Hsla, MotionClock, ObjectFit, PaintMotion, Pose, StyledImage};

// The story colors are independent of the user's selected app theme.
pub(super) fn tones(scene: Scene) -> Tones {
    use Scene::*;
    let (paper, ink, pop, cool, glow, other) = match scene {
        Cover => (0x0d0c16, 0xfffdf8, 0xc3ff4c, 0x46eec9, 0x7e57ff, 0xee8cff),
        First => (0xdacdff, 0x2b144c, 0x5527ba, 0x8251ff, 0xff9e54, 0xf04474),
        Messages => (0x14112e, 0xfffdf8, 0xc0ff43, 0x90ed48, 0x7545fe, 0xadb5ff),
        Reactions => (0x520a32, 0xfff4f0, 0xffccdb, 0xff385e, 0xff7d3e, 0xffdf8d),
        Calendar => (0x091e22, 0xfffdf8, 0x99ffbe, 0x32ecc7, 0x0b9a8b, 0xe4ff5e),
        Peak => (0x4233cc, 0xfffdf8, 0xfbff78, 0xffac42, 0xed87ea, 0xbcb0ff),
        Rewards => (0x301225, 0xfffdf8, 0xffda55, 0xfc6125, 0xbe413b, 0xf7b04d),
        Events => (0xff9eac, 0x2b123e, 0x421693, 0x5f3ddb, 0xec4465, 0xfd6229),
        Final => (0x0a0a15, 0xfffdf8, 0xc3ff4c, 0x46eec9, 0x463492, 0xee8cff),
    };
    Tones {
        paper,
        ink,
        pop,
        cool,
        glow,
        other,
    }
}

/// Whether the scene shows the account's picture at all.
pub(super) fn has_portrait(scene: Scene) -> bool {
    matches!(scene, Scene::Cover | Scene::First | Scene::Events | Scene::Final)
}

fn number(n: u64) -> String {
    let language = crate::i18n::language();
    let sep = match language {
        "tr" | "de" | "nl" | "es" | "el" | "pt" => '.',
        "ar" => '٬',
        "az" | "fr" | "pl" | "uk" | "ru" | "uz" => '\u{202f}',
        _ => ',',
    };
    let digits = n.to_string();
    let mut result = String::new();
    for (i, ch) in digits.bytes().enumerate() {
        if i != 0 && (digits.len() - i) % 3 == 0 {
            result.push(sep);
        }
        result.push(if language == "ar" {
            char::from_u32(0x660 + u32::from(ch - b'0')).unwrap()
        } else {
            ch as char
        });
    }
    result
}

fn date(value: NaiveDate, format: &str) -> String {
    value
        .format_localized(format, crate::dates::locale_for(crate::i18n::language()))
        .to_string()
}

fn day(value: NaiveDate) -> String {
    date(
        value,
        if crate::i18n::language() == "en" {
            "%B %-d"
        } else {
            "%-d %B"
        },
    )
}

/// `toLocaleLowerCase`: only Turkish and Azerbaijani pair the dotted and dotless letters.
fn lower(key: &'static str) -> String {
    let text = tr(key);
    if matches!(crate::i18n::language(), "tr" | "az") {
        text.chars()
            .flat_map(|c| match c {
                'İ' => vec!['i'],
                'I' => vec!['ı'],
                c => c.to_lowercase().collect(),
            })
            .collect()
    } else {
        text.to_lowercase()
    }
}

/// The words the drawings contain.
pub(super) fn words(data: Summary, name: &str) -> art::Words {
    let peak = data.calendar.map(|c| c.peak);
    let text = |format: &str| peak.map(|day| date(day, format)).unwrap_or_default();
    art::Words {
        year: YEAR.to_string(),
        name: name.to_owned(),
        initial: crate::home::initial(name).to_string(),
        month: text("%B"),
        day: peak.map(|day| number(day.day().into())).unwrap_or_default(),
        weekday: text("%A"),
        count: number(data.rsvps.unwrap_or_default()),
        caption: tr("profileYear.rsvps").to_string(),
        rtl: crate::i18n::rtl(),
    }
}

pub(super) fn signature(data: &Summary) -> poster::Emblem {
    match data.title() {
        "profileYear.heart" => poster::Emblem::Heart,
        "profileYear.collector" => poster::Emblem::Coin,
        _ => poster::Emblem::Chat,
    }
}

#[derive(Clone, Copy)]
struct Kit<'a> {
    clock: &'a Year,
    /// One `cqw` in pixels.
    unit: f32,
    tones: Tones,
    scene: Scene,
    animate: bool,
    /// The middle of the story in the window.
    middle: gpui::Pixels,
    /// The time of the endless motions, which pause with the story.
    ambient: MotionClock,
    rtl: bool,
}

impl Kit<'_> {
    fn u(&self, n: f32) -> gpui::Pixels {
        px(self.unit * n)
    }

    fn label(&self, text: impl Into<SharedString>, size: f32, weight: f32, leading: f32) -> gpui::Div {
        div()
            .min_w_0()
            .max_w_full()
            .text_size(self.u(size))
            .line_height(self.u(size * leading))
            .text_center()
            .font(inter(FontWeight(weight)))
            .whitespace_normal()
            .child(text.into())
    }

    fn title(&self, text: impl Into<SharedString>) -> gpui::Div {
        self.label(text, 8.2, 800., 1.045)
    }

    fn body(&self, text: impl Into<SharedString>) -> gpui::Div {
        self.label(text, 4.7, 550., 1.24)
    }

    /// An entrance of the scene, at most `length` seconds long.
    fn once(&self, child: gpui::Div, length: f32, pose: impl Fn(f32) -> Pose + 'static) -> AnyElement {
        if self.animate {
            paint_motion(child, self.clock.entrance(length), pose).into_any_element()
        } else {
            child.into_any_element()
        }
    }

    /// `animation: enter` of a frame's child, with its delay.
    fn enter(&self, part: usize, child: gpui::Div) -> AnyElement {
        let (delay, u) = ([0., 0.08, 0.18, 0.][part.min(3)], self.unit);
        self.once(child, delay + 0.56, move |t| motion::enter(t, delay, u))
    }

    /// A picture `w` by `h` units with its corner at `x`, `y`.
    fn picture(&self, image: &Arc<gpui::RenderImage>, x: f32, y: f32, w: f32, h: f32) -> gpui::Img {
        gpui::img(image.clone())
            .absolute()
            .left(self.u(x))
            .top(self.u(y))
            .w(self.u(w))
            .h(self.u(h))
            .object_fit(ObjectFit::Fill)
    }

    /// The large counter; its digits land one after another.
    fn big(&self, value: u64) -> gpui::Div {
        let text = number(value);
        let letters = text.chars().count() as f32;
        let size = (126. / letters).min(if self.scene == Scene::Peak { 21. } else { 35. });
        let mut row = div()
            .flex()
            .flex_none()
            .justify_center()
            .font(inter(FontWeight::BLACK))
            .text_size(self.u(size))
            .line_height(self.u(size * 0.91))
            .text_color(rgb(self.tones.pop));
        for (i, digit) in text.chars().enumerate() {
            let cell = div()
                .flex_none()
                .whitespace_nowrap()
                .when(i > 0, |d| d.ml(self.u(-size * 0.02)))
                .child(SharedString::from(digit.to_string()));
            if !self.animate {
                row = row.child(cell);
                continue;
            }
            let delay = i.min(8) as f32 * 0.06;
            let height = self.unit * size * 0.91;
            row = row.child(
                paint_motion(cell, self.clock.entrance(delay + motion::DIGIT.0), move |t| {
                    motion::flip(t, delay, motion::DIGIT.0, motion::DIGIT.1, height, 0.)
                })
                .origin(0.5, 0.8)
                .seen_from(self.middle, 1. / (60. * self.unit)),
            );
        }
        row
    }

    fn center(&self) -> gpui::Div {
        div()
            .relative()
            .w_full()
            .min_w_0()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(self.u(2.))
    }

    fn row(&self) -> gpui::Div {
        div()
            .flex()
            .items_center()
            .min_w_0()
            .max_w_full()
            .when(self.rtl, |d| d.flex_row_reverse())
    }

    fn tag(&self, symbol: Option<&'static str>, text: impl Into<SharedString>) -> gpui::Div {
        self.row()
            .flex_none()
            .justify_center()
            .gap(self.u(1.5))
            .py(self.u(2.))
            .px(self.u(4.))
            .rounded_full()
            .border_1()
            .border_color(rgb(self.tones.ink))
            .when_some(symbol, |d, symbol| {
                d.child(icon(symbol, 18., rgb(self.tones.ink)).flex_none())
            })
            .child(self.label(text, 3.7, 700., 1.24))
    }

    fn tags(&self, entries: Vec<(u64, &'static str, SharedString)>) -> Option<gpui::Div> {
        let mut row = self
            .row()
            .flex_none()
            .flex_wrap()
            .justify_center()
            .gap_x(self.u(4.))
            .gap_y(self.u(1.8))
            .pt(self.u(4.))
            .border_t_1()
            .border_color(gpui::rgba(0xffffff45));
        let mut any = false;
        for (value, symbol, text) in entries {
            any = true;
            row = row.child(
                self.row()
                    .flex_none()
                    .gap(self.u(1.3))
                    .child(icon(symbol, self.unit * 4.4, rgb(self.tones.pop)).flex_none())
                    .child(self.label(format!("{} {text}", number(value)), 3.6, 600., 1.15)),
            );
        }
        any.then_some(row)
    }

    /// The account's picture where nothing tilts it.
    fn portrait(&self, picture: Option<&Arc<gpui::RenderImage>>, name: &str, size: f32, letter: f32) -> gpui::Div {
        div()
            .flex_none()
            .size(self.u(size))
            .rounded_full()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0x27214c))
            .text_color(rgb(0xffffff))
            .font(inter(FontWeight::BLACK))
            .text_size(self.u(letter))
            .line_height(self.u(letter * 1.15))
            .map(|d| match picture {
                Some(picture) => d.child(
                    gpui::img(picture.clone())
                        .size(self.u(size))
                        .rounded_full()
                        .object_fit(ObjectFit::Cover),
                ),
                None => d.child(crate::home::initial(name)),
            })
    }

    fn sparkle(&self, (spark, image): &(Spark, Arc<gpui::RenderImage>)) -> PaintMotion {
        let ahead = [0., 0.4, 1., 1.4, 1.9][spark.n];
        let (side, room) = (spark.size * GLINT, spark.size * (GLINT - 1.) / 2.);
        paint_motion(
            self.picture(image, spark.x - room, spark.y - room, side, side),
            self.ambient,
            move |at| if at < 0. { Pose::default() } else { motion::shine(at + ahead) },
        )
        .reach(0.2)
    }

    fn float(&self, item: &Float) -> impl Iterator<Item = PaintMotion> {
        let spot = item.spot;
        let (u, mirrored) = (self.unit, spot.kind == poster::Emblem::Reply);
        let hover = move |at: f32| {
            let at = if at < 0. { 0. } else { at + spot.ahead };
            motion::hover(at, spot.tilt, mirrored, spot.beats, u)
        };
        let side = spot.width + 2. * SHADOW;
        let layer = |image| {
            let still = self.picture(image, spot.x - side / 2., spot.y - side / 2., side, side);
            (still, self.ambient)
        };
        let (body, clock) = layer(&item.image);
        let face = item.face.as_ref().map(layer).map(|(face, clock)| {
            // The eyes close towards 45% of the emblem's height.
            let line = -0.05 * spot.width * u;
            paint_motion(face, clock, move |at| {
                hover(at).translate(0., line).scale(1., motion::blink(at.max(0.))).translate(0., -line)
            })
            .reach(0.1)
        });
        std::iter::once(paint_motion(body, clock, hover).reach(0.1)).chain(face)
    }

    /// The rings turn, their fade stays.
    fn halo(&self, (halo, image): &(Halo, Arc<gpui::RenderImage>), middle: f32) -> PaintMotion {
        let (w, h, side) = (halo.width * halo.stretch.0, halo.width * halo.stretch.1, halo.side());
        let (x, y) = halo.stretch;
        let rings = paint_motion(
            self.picture(image, (w - side) / 2., (h - side) / 2., side, side),
            self.ambient,
            // Without motion the web shows them level.
            move |at| Pose::default().scale(x, y).rotate(if at < 0. { 0. } else { motion::drift(at) }),
        )
        .reach(0.25);
        paint_fade(
            div()
                .absolute()
                .left(self.u(middle - w / 2.))
                .top(self.u(halo.y - h / 2.))
                .w(self.u(w))
                .h(self.u(h))
                .child(rings),
            false,
            halo.fade,
        )
    }

    /// The drawn block of a scene: its rings, its card, the emblems above it and the sparkles.
    fn art(&self, drawn: Option<&Drawings>, block: f32) -> gpui::Div {
        let stage = div().relative().w_full().flex_none().h(self.u(block));
        let Some(drawn) = drawn else { return stage };
        stage
            .children(drawn.rings.as_ref().map(|rings| self.halo(rings, BLOCK / 2.)))
            .children(self.card(drawn))
            .children(drawn.floats.iter().flat_map(|item| self.float(item)))
            .children(drawn.sparkles.iter().map(|spark| self.sparkle(spark)))
    }

    fn card(&self, drawn: &Drawings) -> Option<AnyElement> {
        let (deal, panel) = drawn.panel.as_ref()?;
        let sheet = |panel: &art::Panel, top: f32| self.picture(&panel.image, 0., panel.top - top, 100., panel.height);
        // A box as large as the card's picture, so that everything on it lands together.
        let mut card = div()
            .absolute()
            .left(self.u(-PAD))
            .top(self.u(panel.top))
            .w(self.u(100.))
            .h(self.u(panel.height))
            .child(sheet(panel, panel.top));
        let Some(Deal { y, tilt, seconds, curve }) = *deal else {
            return Some(card.into_any_element());
        };
        let u = self.unit;
        if let Some(count) = &drawn.count {
            // The digits turn on a line that is tilted with the ticket.
            let (sin, cos) = tilt.to_radians().sin_cos();
            let down = count.pivot - y;
            for (i, digit) in count.digits.iter().enumerate() {
                let picture = sheet(digit, panel.top);
                let delay = i.min(8) as f32 * 0.06;
                let height = self.unit * 100. / count.digits.len() as f32 * 0.91;
                card = card.child(if self.animate {
                    paint_motion(picture, self.clock.entrance(delay + motion::DIGIT.0), move |t| {
                        let flip = motion::flip(t, delay, motion::DIGIT.0, motion::DIGIT.1, height, 1. / (60. * u));
                        Pose::default().rotate(tilt).join(flip).rotate(-tilt)
                    })
                    .origin(0.5 - down * sin / 100., (y + down * cos - digit.top) / digit.height)
                    .into_any_element()
                } else {
                    picture.into_any_element()
                });
            }
        }
        if !self.animate {
            return Some(card.into_any_element());
        }
        Some(
            paint_motion(card, self.clock.entrance(seconds), move |t| {
                motion::deal(t, seconds, curve, tilt, u)
            })
            .origin(0.5, (y - panel.top) / panel.height)
            .into_any_element(),
        )
    }

    fn graph(&self, c: summary::Calendar) -> gpui::Div {
        const HEIGHT: f32 = 29.;
        let best = c.peak_month();
        let max = c.monthly[best].max(1);
        let other = rgb(self.tones.other);
        let mut bars = div()
            .relative()
            .flex()
            .w_full()
            .h(self.u(HEIGHT))
            .mb(self.u(10.))
            .gap(self.u(1.6))
            .children((0..4).map(|line| {
                div()
                    .absolute()
                    .left_0()
                    .w_full()
                    .h(px(1.))
                    .bottom(self.u(HEIGHT * line as f32 / 4.))
                    .bg(gpui::rgba(0xffffff20))
            }));
        for (i, value) in c.monthly.into_iter().enumerate() {
            let top = i == best;
            let month = NaiveDate::from_ymd_opt(YEAR, i as u32 + 1, 1).unwrap();
            let narrow: String = date(month, "%B").chars().take(1).flat_map(char::to_uppercase).collect();
            let height = self.unit * HEIGHT * (value as f32 / max as f32).max(0.02);
            let bar = div()
                .w_full()
                .h(px(height))
                .rounded(self.u(4.))
                .when(top, |d| {
                    d.bg(other).shadow(vec![gpui::BoxShadow {
                        color: Hsla::from(gpui::rgba(0xb0ff5d66)),
                        offset: gpui::point(px(0.), px(0.)),
                        blur_radius: self.u(7.),
                        spread_radius: px(0.),
                    }])
                })
                .when(!top, |d| {
                    d.bg(linear_gradient(
                        180.,
                        linear_color_stop(rgb(self.tones.cool), 0.),
                        linear_color_stop(rgb(0x1f877e), 1.),
                    ))
                });
            let bar = if self.animate {
                let delay = i as f32 * 0.045;
                paint_motion(bar, self.clock.entrance(delay + 0.72), move |t| motion::grow(t, delay))
                    .origin(0.5, 1.)
                    .into_any_element()
            } else {
                bar.into_any_element()
            };
            bars = bars.child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_end()
                    .child(bar)
                    .child(
                        self.label(narrow, 3.2, 650., 1.15)
                            .absolute()
                            .left_0()
                            .w_full()
                            .top(self.u(HEIGHT + 1.8))
                            .when(top, |d| d.text_color(other)),
                    )
                    .when(top, |d| {
                        let count = self
                            .label(number(value), 3.6, 800., 1.15)
                            .whitespace_nowrap()
                            .text_color(other);
                        let holder = div().absolute().flex().bottom(self.u(HEIGHT + 1.6)).w(self.u(30.));
                        let holder = match i {
                            0 => holder.left_0().child(count),
                            11 => holder.right_0().justify_end().child(count),
                            _ => holder.left(self.u(-15. + 2.92)).justify_center().child(count),
                        };
                        d.child(self.once(holder, 1.26, |t| motion::reveal(t, 0.86, 0.4, false)))
                    }),
            );
        }
        let month = NaiveDate::from_ymd_opt(YEAR, best as u32 + 1, 1).unwrap();
        div()
            .w_full()
            .flex_none()
            .pt(self.u(5.))
            .flex()
            .flex_col()
            .items_center()
            .child(bars)
            .child(
                self.row()
                    .justify_center()
                    .flex_wrap()
                    .gap_x(self.u(1.2))
                    .child(self.body(tr("profileYear.month")))
                    .child(self.label(date(month, "%B"), 4.7, 800., 1.24).text_color(other)),
            )
    }

    fn finale(
        &self,
        data: Summary,
        name: &str,
        picture: Option<&Arc<gpui::RenderImage>>,
        drawn: Option<&Drawings>,
    ) -> gpui::Div {
        const SIDE: f32 = 7.5;
        let ink = rgb(self.tones.ink);
        let chat = data.chat.unwrap_or_default();
        let reward = data.rewards.unwrap_or_default();
        let coins = reward.jubit != 0;
        let preferred = match signature(&data) {
            poster::Emblem::Heart => 1,
            poster::Emblem::Coin => 3,
            _ => 0,
        };
        let jubit = SharedString::from("Jubit");
        let totals = [
            (
                chat.messages,
                tr("profileYear.messages"),
                tr("profileYear.sent"),
                "icons/solar-chat-round-dots-bold-duotone.svg",
                0xc2ff50,
            ),
            (
                chat.reactions,
                tr("profileYear.reactions"),
                tr("profileYear.reacted"),
                "icons/solar-heart-bold-duotone.svg",
                0xff8fae,
            ),
            (
                chat.active,
                tr("profileYear.activeDays"),
                tr("profileYear.active"),
                "icons/solar-bolt-bold-duotone.svg",
                0x69edda,
            ),
            (
                if coins { reward.jubit } else { reward.claimed },
                if coins { jubit.clone() } else { tr("profileYear.tasks") },
                if coins { jubit } else { tr("profileYear.tasks") },
                if coins {
                    "icons/solar-wallet-bold-duotone.svg"
                } else {
                    action_icons::CHECKLIST
                },
                0xffdb76,
            ),
            (
                data.rsvps.unwrap_or_default(),
                tr("profileYear.rsvps"),
                tr("profileYear.rsvps"),
                action_icons::EVENT,
                0xc4afff,
            ),
        ];
        let lead = if totals[preferred].0 > 0 {
            Some(preferred)
        } else {
            totals.iter().position(|total| total.0 != 0)
        };
        let text = lead.map_or_else(|| YEAR.to_string(), |i| number(totals[i].0));
        let size = (125. / text.chars().count() as f32).min(32.);
        let tally = rgb(lead.map_or(self.tones.pop, |i| totals[i].4));

        let byline = self
            .row()
            .flex_none()
            .gap(self.u(3.4))
            .child(
                // Two rings around the picture: the paper, then lilac. They take no room.
                div()
                    .flex_none()
                    .m(self.u(-1.1))
                    .p(self.u(0.45))
                    .rounded_full()
                    .bg(rgb(0xc8b8ff))
                    .child(
                        div()
                            .p(self.u(0.65))
                            .rounded_full()
                            .bg(rgb(self.tones.paper))
                            .child(self.portrait(picture, name, 13.6, 7.)),
                    ),
            )
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .when(self.rtl, |d| d.items_end())
                    .when(!self.rtl, |d| d.items_start())
                    .child(self.label(name.to_owned(), 6.6, 800., 1.15).truncate())
                    .child(
                        self.label(tr(data.title()), 4., 540., 1.2)
                            .mt(self.u(0.6))
                            .when(self.rtl, |d| d.text_right())
                            .when(!self.rtl, |d| d.text_left())
                            .text_color(rgb(0xd8d4f3)),
                    ),
            );

        let mut climax = div()
            .relative()
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .pt(self.u(9.))
            .pb(self.u(11.));
        if let Some((drawn, (_, planet))) = drawn.and_then(|d| Some((d, d.panel.as_ref()?))) {
            let u = self.unit;
            let layer = |panel: &art::Panel| {
                div().absolute().inset_0().child(self.picture(&panel.image, 0., 0., 100., panel.height))
            };
            climax = climax.child(
                div()
                    .absolute()
                    .left(self.u(-SIDE))
                    .bottom(self.u(drawn.block - planet.height))
                    .w(self.u(100.))
                    .h(self.u(planet.height))
                    .children(
                        drawn.sky.as_ref().map(|sky| self.once(layer(sky), 0.86, |t| motion::reveal(t, 0., 0.86, true))),
                    )
                    .children(drawn.sparkles.iter().map(|spark| self.sparkle(spark)))
                    .child(self.once(layer(planet), 1., move |t| motion::sunrise(t, u))),
            );
        }
        climax = climax
            .child({
                let height = self.unit * size;
                let text = self.label(text, size, 900., 1.).relative().whitespace_nowrap().text_color(tally);
                self.once(text, 0.82, move |t| motion::flip(t, 0.12, 0.7, [0.17, 0.9, 0.3, 1.1], height, 0.))
            })
            .children(lead.map(|i| {
                self.label(totals[i].2.clone(), 6.3, 750., 1.06)
                    .relative()
                    .mt(self.u(2.35))
                    .text_color(rgb(0xffffff))
            }));

        let mut rest = div().relative().w_full().flex_none().mt(self.u(9.5));
        let mut first = true;
        for (i, (value, caption, _, symbol, color)) in totals.into_iter().enumerate() {
            if Some(i) == lead || value == 0 {
                continue;
            }
            rest = rest.child(
                self.row()
                    .w_full()
                    .min_h(self.u(12.))
                    .py(self.u(1.6))
                    .gap(self.u(3.4))
                    .when(!first, |d| d.border_t_1().border_color(gpui::rgba(0xffffff1a)))
                    .child(icon(symbol, self.unit * 5.7, rgb(color)).flex_none())
                    .child(
                        // GPUI has no letter spacing; this is the web's 4 with its tighter tracking.
                        self.label(caption, 3.85, 520., 1.15)
                            .flex_1()
                            .when(self.rtl, |d| d.text_right())
                            .when(!self.rtl, |d| d.text_left())
                            .text_color(rgb(0xe0deec)),
                    )
                    .child(
                        self.label(number(value), 5.8, 780., 1.05)
                            .flex_none()
                            .whitespace_nowrap()
                            .text_color(ink),
                    ),
            );
            first = false;
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .px(self.u(SIDE))
            .child(self.enter(0, byline))
            .child(self.enter(1, climax))
            .when(!first, |d| d.child(self.enter(2, rest)))
    }
}

/// The scenes with a drawn block are laid out twice, so that the paper can fade away between the drawing
/// and the words. The web fades the drawing as a whole; without this its rings show through the card.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Layer {
    Art,
    Words,
}

/// The place of the drawn block among the parts of a scene.
pub(super) fn art_part(scene: Scene) -> Option<usize> {
    match scene {
        Scene::Calendar | Scene::Final => None,
        Scene::Peak => Some(1),
        _ => Some(0),
    }
}

/// What the paper over the drawing shows while the drawing enters.
pub(super) fn cover(story: &Year, scene: Scene) -> Option<(MotionClock, impl Fn(f32) -> Pose + Copy + 'static)> {
    let delay = if art_part(scene)? == 0 { 0. } else { 0.08 };
    let clock = story.entrance(delay + 0.56);
    story.animate.then_some((clock, move |t| Pose::default().opacity(1. - motion::enter(t, delay, 0.).opacity)))
}

pub(super) fn render(
    story: &Year,
    scene: Scene,
    data: Summary,
    w: f32,
    name: String,
    picture: Option<Arc<gpui::RenderImage>>,
    middle: gpui::Pixels,
    layer: Layer,
) -> AnyElement {
    let kit = Kit {
        clock: story,
        unit: w / 100.,
        tones: tones(scene),
        scene,
        animate: story.animate,
        middle,
        ambient: story.ambient(),
        rtl: crate::i18n::rtl(),
    };
    let drawings = story.drawings(scene);
    let drawn = drawings.as_deref();
    let chat = data.chat.unwrap_or_default();
    let art = |block: f32| kit.art(drawn.filter(|_| layer == Layer::Art), block);
    let mut parts: Vec<gpui::Div> = Vec::new();
    match scene {
        Scene::Cover => {
            let face = div()
                .flex_none()
                .rounded_full()
                .border_2()
                .border_color(rgb(kit.tones.pop))
                .child(kit.portrait(picture.as_ref(), &name, 10. - 4. / kit.unit, 5.));
            parts.push(art(91.));
            parts.push(
                kit.center()
                    .gap(kit.u(2.5))
                    .child(
                        kit.row()
                            .justify_center()
                            .gap(kit.u(2.8))
                            .child(face)
                            .child(kit.label(name, 9., 850., 1.2).truncate()),
                    )
                    .child(kit.body(tr("profileYear.intro")).text_color(rgb(0xd3cdeb))),
            );
        }
        Scene::First => {
            if let Some(first) = story.joined.or(data.calendar.map(|c| c.first)) {
                parts.push(art(67.));
                parts.push(
                    kit.center()
                        .child(kit.body(tr(if story.joined.is_some() {
                            "profileYear.joined"
                        } else {
                            "profileYear.first"
                        })))
                        .child(kit.label(day(first), 12., 800., 1.045))
                        .child(kit.body(format!("{} · {YEAR}", date(first, "%A")))),
                );
                if let (Some(_), Some(c)) = (story.joined, data.calendar) {
                    parts.push(kit.tag(None, format!("{} · {}", tr("profileYear.first"), day(c.first))));
                }
            }
        }
        Scene::Messages => {
            parts.push(art(49.));
            parts.push(
                kit.center()
                    .child(kit.big(chat.messages))
                    .child(kit.title(tr("profileYear.sent"))),
            );
            if let Some(c) = data.calendar {
                parts.extend(
                    kit.tags(
                        [
                            (c.replies, "icons/solar-reply-bold-duotone.svg", tr("forum.replies")),
                            (c.polls, action_icons::POLL, lower("search.poll").into()),
                            (
                                c.attached,
                                "icons/solar-paperclip-bold-duotone.svg",
                                tr("profileYear.attached"),
                            ),
                            (
                                c.forwards,
                                "icons/solar-forward-bold-duotone.svg",
                                lower("chat.forwardedFrom").into(),
                            ),
                        ]
                        .into_iter()
                        .filter(|entry| entry.0 != 0)
                        .collect(),
                    ),
                );
            }
        }
        Scene::Reactions => {
            parts.push(art(66.));
            parts.push(
                kit.center()
                    .child(kit.big(chat.reactions))
                    .child(kit.title(tr("profileYear.reacted"))),
            );
        }
        Scene::Calendar => {
            parts.push(
                kit.center()
                    .children(drawn.and_then(|d| d.rings.as_ref()).map(|rings| kit.halo(rings, BLOCK / 2.)))
                    .child(kit.big(chat.active))
                    .child(kit.label(tr("profileYear.active"), 6.8, 800., 1.045).max_w(kit.u(66.))),
            );
            if let Some(c) = data.calendar {
                parts.push(kit.graph(c));
                if c.streak > 1 {
                    parts.push(kit.tag(
                        Some("icons/solar-bolt-bold-duotone.svg"),
                        crate::i18n::format("profileYear.streak", &[("days", &number(c.streak))]),
                    ));
                }
            }
        }
        Scene::Peak => {
            if let Some(c) = data.calendar {
                parts.push(
                    kit.label(tr("profileYear.peak"), 7.7, 800., 1.03)
                        .py(kit.u(2.))
                        .px(kit.u(4.))
                        .text_color(rgb(kit.tones.pop)),
                );
                parts.push(art(64.));
                parts.push(
                    kit.center()
                        .child(kit.big(c.peak_count))
                        .child(kit.body(tr("profileYear.actions"))),
                );
            }
        }
        Scene::Rewards => {
            let rewards = data.rewards.unwrap_or_default();
            parts.push(art(49.));
            parts.push(
                kit.center()
                    .child(kit.big(rewards.jubit))
                    .child(kit.title("Jubit").text_color(rgb(kit.tones.pop)))
                    .child(kit.body(tr("profileYear.earned"))),
            );
            let mut tags = vec![
                (rewards.days, action_icons::EVENT, lower("moderation.dayLabel").into()),
                (rewards.claimed, action_icons::CHECKLIST, tr("profileYear.tasks")),
            ];
            if rewards.voice != 0 {
                tags.push((
                    rewards.voice,
                    "icons/solar-microphone-bold-duotone.svg",
                    tr("profileYear.voice"),
                ));
            }
            parts.extend(kit.tags(tags));
        }
        Scene::Events => parts.push(art(drawn.map_or(104., |d| d.block))),
        Scene::Final => {
            return kit
                .finale(data, &name, picture.as_ref(), drawn)
                .into_any_element()
        }
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(kit.u(6.))
        .px(kit.u(PAD))
        .children(
            parts
                .into_iter()
                .enumerate()
                .map(|(i, part)| match (layer, art_part(scene) == Some(i)) {
                    (Layer::Words, _) => kit.enter(i, part.flex_none()),
                    (Layer::Art, false) => part.flex_none().invisible().into_any_element(),
                    (Layer::Art, true) => {
                        let (delay, u) = (if i == 0 { 0. } else { 0.08 }, kit.unit);
                        kit.once(part.flex_none(), delay + 0.56, move |t| motion::enter(t, delay, u).opacity(1.))
                    }
                }),
        )
        .into_any_element()
}
