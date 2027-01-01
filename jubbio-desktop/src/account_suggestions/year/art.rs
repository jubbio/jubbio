//! Everything the story draws rather than lays out. The heavy scenes are rasterized away from the
//! interface thread, one scene ahead, and dropped from the atlas when the story closes.
use super::{
    frame,
    motion::Curve,
    poster::{self, Emblem, Portrait, Raster, Rings, Sheet, Tones, BLOCK, RING_ROOM},
    summary::Scene,
};
use gpui::RenderImage;
use std::{
    cell::RefCell,
    sync::{Arc, OnceLock},
};

type Image = Arc<RenderImage>;

/// GPUI keeps straight BGRA.
fn image(raster: Option<Raster>) -> Image {
    let (width, height, mut pixels) = raster.map_or((1, 1, vec![0; 4]), |r| (r.width, r.height, r.pixels));
    for pixel in pixels.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    let picture = image::RgbaImage::from_raw(width, height, pixels).unwrap_or_else(|| image::RgbaImage::new(1, 1));
    Arc::new(RenderImage::new([image::Frame::new(picture)]))
}

/// A picture placed in its block, in hundredths of the story's width.
pub(super) struct Panel {
    pub image: Image,
    pub top: f32,
    pub height: f32,
}

impl Panel {
    fn new(sheet: &Sheet, scale: f32, picture: Option<&Portrait>) -> Self {
        Self {
            image: image(sheet.draw(scale, picture)),
            top: sheet.top,
            height: sheet.height,
        }
    }
}

/// An emblem that hovers over its block; `x` and `y` are its middle.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    pub kind: Emblem,
    pub width: f32,
    pub x: f32,
    pub y: f32,
    pub tilt: f32,
    /// Seconds the animation runs ahead.
    pub ahead: f32,
    pub beats: bool,
}

pub(super) struct Float {
    pub spot: Spot,
    pub image: Image,
    pub face: Option<Image>,
}

/// Rings `width` units wide around `y`, squeezed by `stretch` and faded by shares of their own height.
#[derive(Clone, Copy)]
pub(super) struct Halo {
    pub y: f32,
    pub width: f32,
    pub stretch: (f32, f32),
    pub fade: [f32; 4],
}

/// How a card lands. `y` is its middle.
#[derive(Clone, Copy)]
pub(super) struct Deal {
    pub y: f32,
    pub tilt: f32,
    pub seconds: f32,
    pub curve: Curve,
}

/// The digits of the ticket, over its card.
pub(super) struct Count {
    pub digits: Vec<Panel>,
    pub pivot: f32,
}

/// A sparkle at its unscaled corner. `n` picks the delay of the stylesheet.
#[derive(Clone, Copy)]
pub(super) struct Spark {
    pub n: usize,
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

pub(super) struct Drawings {
    pub light: Image,
    pub rings: Option<(Halo, Image)>,
    pub panel: Option<(Option<Deal>, Panel)>,
    pub count: Option<Count>,
    /// The glow behind the planet of the finale.
    pub sky: Option<Panel>,
    pub floats: Vec<Float>,
    pub sparkles: Vec<(Spark, Image)>,
    /// Height of the block the panel belongs to.
    pub block: f32,
}

/// The words a drawing contains.
#[derive(Clone, Default)]
pub(super) struct Words {
    pub year: String,
    pub name: String,
    pub initial: String,
    pub month: String,
    pub day: String,
    pub weekday: String,
    pub count: String,
    pub caption: String,
    pub rtl: bool,
}

pub(super) struct Order {
    pub scene: Scene,
    pub seed: u32,
    pub months: [u64; 12],
    pub words: Words,
    pub portrait: Option<Portrait>,
    /// The story's height in the same units.
    pub height: f32,
    pub signature: Emblem,
    /// Screen pixels in one unit.
    pub scale: f32,
}

pub(super) fn spots(scene: Scene, signature: Emblem) -> Vec<Spot> {
    const MID: f32 = BLOCK / 2.;
    let spot = |kind, width: f32, x, y, tilt, ahead| Spot {
        kind,
        width,
        x,
        y,
        tilt,
        ahead,
        beats: false,
    };
    // Percentages of the block, as in the stylesheet.
    let from_right = |width: f32| BLOCK * 0.94 - width / 2.;
    match scene {
        Scene::Cover => vec![spot(signature, 51., MID, 61.9, 12., 0.)],
        Scene::Messages => vec![
            spot(Emblem::Chat, 47., BLOCK * 0.13 + 23.5, 24.5, -12., 0.),
            spot(Emblem::Reply, 26., from_right(26.), 19.6 + 13., 19., 1.6),
        ],
        Scene::Reactions => vec![
            Spot {
                beats: true,
                ..spot(Emblem::Heart, 62., MID, 33., 10., 0.)
            },
            spot(Emblem::Heart, 22., from_right(22.), 11., 25., 1.6),
            spot(Emblem::Heart, 20., BLOCK * 0.07 + 10., 64.68 - 10., -20., 3.),
        ],
        Scene::Rewards => vec![
            spot(Emblem::Coin, 26., from_right(26.), 1.47 + 13., 19., 1.6),
            spot(Emblem::Coin, 20., BLOCK * 0.07 + 10., 48.02 - 10., -20., 3.),
            // z-index: 1
            spot(Emblem::Coin, 52., MID, 24.5, -12., 0.),
        ],
        _ => Vec::new(),
    }
}

fn halo(scene: Scene, block: f32) -> Option<Halo> {
    let (y, width, stretch, fade) = match scene {
        Scene::Cover => (39.13, 159., (1., 1.), [0.08, 0.25, 0.69, 0.84]),
        Scene::First | Scene::Peak => (block / 2., 115., (1.25, 0.9), [0.17, 0.3, 0.7, 0.83]),
        Scene::Messages | Scene::Rewards => (block / 2., 116., (1.26, 0.91), [0.18, 0.34, 0.6, 0.76]),
        Scene::Reactions => (block / 2., 143., (1.26, 0.91), [0.18, 0.34, 0.6, 0.76]),
        // 15% of the headline's height.
        Scene::Calendar => (7., 160., (1., 1.), [0.24, 0.33, 0.33, 0.52]),
        Scene::Events => (block / 2., 160., (1., 1.), [0.08, 0.28, 0.72, 0.92]),
        Scene::Final => return None,
    };
    Some(Halo { y, width, stretch, fade })
}

fn sparks(scene: Scene, block: f32) -> Vec<Spark> {
    // left/right and top/bottom percentages of the block.
    let usual = [
        (0.06, 0.22, 8.),
        (0.15, 0.15, 3.5),
        (-0.04, 0.64, 11.),
        (-0.17, 0.82, 4.),
        (0.20, -0.08, 6.),
    ];
    let place = |(n, (x, y, size)): (usize, (f32, f32, f32))| Spark {
        n,
        x: if x < 0. { BLOCK * (1. + x) - size } else { BLOCK * x },
        y: if y < 0. { block * (1. + y) - size } else { block * y },
        size,
    };
    match scene {
        Scene::Cover => [(0.06, 0.63, 8.), (0.15, 0.56, 3.5), usual[2], (-0.17, 0.03, 4.), usual[4]]
            .into_iter()
            .enumerate()
            .map(place)
            .collect(),
        Scene::Events => vec![
            Spark { n: 0, x: BLOCK * -0.03, y: block * 0.12, size: 8. },
            Spark { n: 2, x: BLOCK * 1.05 - 11., y: block * 0.82, size: 11. },
        ],
        // They live in the lower 50 units of the horizon, five below its edge.
        Scene::Final => [
            (5., 23.5, 4.6),
            (10., 16.5, 2.4),
            (96. - 4.4, 9., 4.4),
            (87. - 2.4, 34., 2.4),
            (23., 50. - 7.5 - 2.6, 2.6),
        ]
        .into_iter()
        .enumerate()
        .map(|(n, (x, y, size))| Spark { n, x, y: 25. + y, size })
        .collect(),
        Scene::Calendar => Vec::new(),
        _ => usual.into_iter().enumerate().map(place).collect(),
    }
}

pub(super) fn draw(order: Order) -> Drawings {
    let tones = frame::tones(order.scene);
    let words = &order.words;
    let picture = order.portrait.as_ref();
    let panel = |sheet: &Sheet| Panel::new(sheet, order.scale, picture);
    let card = |sheet: Sheet, y, tilt, seconds, curve| Some((Some(Deal { y, tilt, seconds, curve }), panel(&sheet)));
    let (mut count, mut sky) = (None, None);
    let (panel, block) = match order.scene {
        Scene::Cover => (Some((None, panel(&Rings::cover(&words.year)))), 91.),
        Scene::First => (
            card(Rings::photo(&words.name, &words.initial), 33.5, -7., 0.8, [0.23, 0.95, 0.33, 1.]),
            67.,
        ),
        Scene::Messages | Scene::Rewards => (None, 49.),
        Scene::Reactions => (None, 66.),
        Scene::Calendar => (None, 0.),
        Scene::Peak => (
            card(
                Rings::calendar(&words.month, &words.day, &words.weekday),
                32.,
                7.,
                0.75,
                [0.2, 0.92, 0.3, 1.],
            ),
            64.,
        ),
        Scene::Events => {
            let ticket = Rings::ticket(
                &words.year,
                &words.count,
                &words.caption,
                &words.name,
                &words.initial,
                words.rtl,
            );
            count = Some(Count {
                digits: ticket.digits.iter().map(|digit| Panel::new(digit, order.scale, None)).collect(),
                pivot: ticket.pivot,
            });
            (
                card(ticket.sheet, ticket.height / 2., -6., 0.8, [0.2, 0.9, 0.24, 1.]),
                ticket.height,
            )
        }
        Scene::Final => {
            let [glow, planet] = poster::horizon(tones.paper);
            sky = Some(panel(&glow));
            (Some((None, panel(&planet))), 70.)
        }
    };
    let accent = match order.scene {
        Scene::Events | Scene::Final => 0xffffff,
        _ => tones.pop,
    };
    let rings = Rings {
        seed: order.seed,
        months: order.months,
        tones,
    };
    let sized = |sheet: Sheet| image(poster::draw(&sheet.svg, ((sheet.height * order.scale * sheet.detail).ceil() as u32).max(2)));
    Drawings {
        light: image(poster::light(tones.glow, order.height).draw(order.scale, None)),
        rings: halo(order.scene, block).map(|halo| (halo, sized(rings.turning(halo.width)))),
        panel,
        count,
        sky,
        floats: spots(order.scene, order.signature)
            .into_iter()
            .map(|spot| {
                let (body, face) = poster::floating(spot.kind, spot.width);
                Float { spot, image: sized(body), face: face.map(sized) }
            })
            .collect(),
        sparkles: sparks(order.scene, block)
            .into_iter()
            .map(|spark| {
                let color = if spark.n == 2 { accent } else { 0xffffff };
                let side = (spark.size * poster::GLINT * order.scale).ceil().max(4.);
                (spark, image(poster::draw(&poster::sparkle(color), side as u32)))
            })
            .collect(),
        block,
    }
}

impl Drawings {
    pub fn images(&self) -> impl Iterator<Item = Image> + '_ {
        std::iter::once(&self.light)
            .chain(self.rings.iter().map(|(_, image)| image))
            .chain(self.panel.iter().map(|(_, p)| &p.image))
            .chain(self.count.iter().flat_map(|c| c.digits.iter().map(|d| &d.image)))
            .chain(self.sky.iter().map(|p| &p.image))
            .chain(self.floats.iter().flat_map(|f| std::iter::once(&f.image).chain(&f.face)))
            .chain(self.sparkles.iter().map(|(_, image)| image))
            .cloned()
    }
}

impl Halo {
    /// The side of the drawn picture, which has room for the outermost ring.
    pub fn side(&self) -> f32 {
        self.width * RING_ROOM
    }
}

/// The contours of the dashboard banner and of the Seyir launcher, which each keep one picture.
pub(super) fn banner_art(seed: u32, launcher: bool) -> Image {
    thread_local! {
        static ART: RefCell<Vec<((u32, bool), Image)>> = const { RefCell::new(Vec::new()) };
    }
    ART.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((_, image)) = cache.iter().find(|(key, _)| *key == (seed, launcher)) {
            return image.clone();
        }
        // An account switch replaces the previous banner.
        cache.retain(|((_, old), _)| *old != launcher);
        let tones: Tones = frame::tones(Scene::Cover);
        let art = image(poster::draw(&poster::ring(seed, tones), 760));
        cache.push(((seed, launcher), art.clone()));
        art
    })
}

/// The bubble of the banner, tilted like `.stamp`.
pub(super) fn stamp() -> Image {
    static STAMP: OnceLock<Image> = OnceLock::new();
    STAMP
        .get_or_init(|| image(poster::draw(&poster::stamp(Emblem::Chat, -13.), 320)))
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Scene; 9] = [
        Scene::Cover,
        Scene::First,
        Scene::Messages,
        Scene::Reactions,
        Scene::Calendar,
        Scene::Peak,
        Scene::Rewards,
        Scene::Events,
        Scene::Final,
    ];

    #[test]
    fn every_scene_draws_with_hostile_names_in_both_directions() {
        for scene in ALL {
            for rtl in [false, true] {
                // Only the ticket is mirrored.
                if rtl && scene != Scene::Events {
                    continue;
                }
                let drawn = draw(Order {
                    scene,
                    seed: 7,
                    months: [0, 4, 0, 2, 3, 0, 0, 0, 0, 1, 8, 6],
                    words: Words {
                        year: "2026".into(),
                        name: "</text><b>&\"محمد 🎉 very long name that cannot fit".into(),
                        initial: "<".into(),
                        month: "November".into(),
                        day: "27".into(),
                        weekday: "Freitag".into(),
                        count: "9.007.199.254".into(),
                        caption: "Katılım bildirdiğin geçmiş etkinlikler".into(),
                        rtl,
                    },
                    portrait: Some(Portrait {
                        width: 2,
                        height: 3,
                        pixels: [30, 20, 10, 255].repeat(6),
                    }),
                    height: 177.8,
                    signature: Emblem::Heart,
                    scale: 1.5,
                });
                if let Some((_, panel)) = &drawn.panel {
                    let wide = if scene == Scene::Final { 90 } else { 150 };
                    assert_eq!(i32::from(panel.image.size(0).width), wide, "{scene:?} was not rendered");
                }
                assert_eq!(drawn.count.as_ref().map(|count| count.digits.len()), (scene == Scene::Events).then_some(13));
                assert!(drawn.images().all(|image| i32::from(image.size(0).width) > 1), "{scene:?}");
            }
        }
    }
}
