use super::{visible, Choices};
use gpui::{
    div, img, prelude::*, px, AnyElement, App, Corners, ImageStream, ObjectFit, Pixels, RenderImage, SharedString, Window,
};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, Weak};

struct Asset {
    still: &'static str,
    motion: &'static str,
    clip: OnceLock<Option<&'static [u8]>>,
    poster: OnceLock<Option<Arc<RenderImage>>>,
}
impl Asset {
    // The UI crate already embeds every file under assets/. Cache only a
    // reference to its copy, looking it up on first use of this effect.
    fn motion_bytes(&self) -> Option<&'static [u8]> {
        *self.clip.get_or_init(|| crate::embedded_asset(self.motion))
    }
}

macro_rules! art {
    ($key:literal) => {
        Asset {
            still: concat!("profile-effects/", $key, ".webp"),
            motion: concat!("profile-effects/", $key, ".motion.webp"),
            clip: OnceLock::new(),
            poster: OnceLock::new(),
        }
    };
}
static ART: [[Asset; 3]; 10] = [
    [art!("summit"), art!("crescent"), art!("aurora")],
    [art!("sakura"), art!("blossom"), art!("petals")],
    [art!("turkiye_flag"), art!("turkiye_frame"), art!("turkiye")],
    [art!("azerbaijan_flag"), art!("azerbaijan_frame"), art!("azerbaijan")],
    [art!("tide"), art!("koi"), art!("abyss")],
    [art!("synthwave"), art!("headset"), art!("afterglow")],
    [art!("saturn"), art!("orbit"), art!("eclipse")],
    [art!("grove"), art!("fae"), art!("fireflies")],
    [art!("ember"), art!("phoenix"), art!("inferno")],
    [art!("voltage"), art!("shards"), art!("overdrive")],
];
const TINT: [u32; 10] = [
    0x697aff, 0xff629f, 0xee142b, 0x10b8d6, 0x00b9ee, 0xf33b98, 0x328fe4, 0x0dd595, 0xff6020, 0x965fc3,
];

struct Playback {
    _decoder: Arc<dyn ImageStream>,
    image: Arc<RenderImage>,
}
#[derive(Default)]
struct Loops(HashMap<(usize, usize), Weak<Playback>>);
impl gpui::Global for Loops {}

// Only the garden scenes have branches fixed to opposite corners. Load
// their matching composition on demand, sharing the usual poster and clock.
fn garden_motion(scene: &str, surface: &str) -> Option<&'static str> {
    match (scene, surface) {
        ("petals", "dm-profile") => Some("profile-effects/petals.tall.motion.webp"),
        ("fireflies", "dm-profile") => Some("profile-effects/fireflies.tall.motion.webp"),
        ("petals", "popover" | "profile-row") => Some("profile-effects/petals.compact.motion.webp"),
        ("fireflies", "popover" | "profile-row") => Some("profile-effects/fireflies.compact.motion.webp"),
        _ => None,
    }
}

// These scenes play across the banner and have a second picture standing on
// the lower edge, so that both stay in place on a card of any height.
fn floor_motion(scene: &str) -> Option<&'static str> {
    match scene {
        "aurora" => Some("profile-effects/aurora.floor.motion.webp"),
        "turkiye" => Some("profile-effects/turkiye.floor.motion.webp"),
        "azerbaijan" => Some("profile-effects/azerbaijan.floor.motion.webp"),
        _ => None,
    }
}

fn playback(slot: usize, i: usize, variant: Option<&'static str>, cx: &mut App) -> Option<Arc<Playback>> {
    let repeat = slot != 2;
    let loops = cx.default_global::<Loops>();
    if repeat {
        if let Some(player) = loops.0.get(&(slot, i)).and_then(Weak::upgrade) {
            return Some(player);
        }
    }
    let bytes = variant.and_then(crate::embedded_asset).or_else(|| ART[i][slot].motion_bytes())?;
    let (decoder, image) = crate::media::local_motion(bytes, repeat)?;
    let player = Arc::new(Playback {
        _decoder: decoder,
        image,
    });
    if repeat {
        loops.0.insert((slot, i), Arc::downgrade(&player));
    }
    Some(player)
}

/// Where a picture sits in its box.
#[derive(Clone, Copy, PartialEq)]
enum Pin {
    Fill,
    Top,
    Bottom,
}

/// A stream lives exactly as long as its element. Opening scenes play once per
/// mounted surface. Visible avatars using the same decoration share a decoder.
#[derive(IntoElement)]
struct Art {
    slot: usize,
    i: usize,
    playing: bool,
    variant: Option<&'static str>,
    key: SharedString,
    /// The picture is not cut by its box's rounded corners, so it takes them itself.
    corners: Corners<Pixels>,
    pin: Pin,
}

fn fit(slot: usize) -> ObjectFit {
    match slot {
        1 => ObjectFit::Contain,
        _ => ObjectFit::Cover,
    }
}

impl RenderOnce for Art {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { slot, i, playing, variant, key, corners, pin } = self;
        let asset = &ART[i][slot];
        let image = if playing && super::enabled() && crate::navigation::animations_enabled() {
            let state =
                window.use_keyed_state((gpui::ElementId::Name(key.clone()), "profile-art"), cx, move |_, cx| {
                    playback(slot, i, variant, cx)
                });
            state.read(cx).as_ref().map(|p| p.image.clone())
        } else {
            None
        };
        let image = image.or_else(|| {
            if playing && slot == 2 {
                return None;
            }
            asset
                .poster
                .get_or_init(|| crate::embedded_asset(asset.still).and_then(crate::media::local_still))
                .clone()
        });
        let Some(picture) = image else { return div().absolute() };
        // GPUI resolves an auto-height image with a percentage width to its
        // intrinsic pixel height. Let layout size the frame from the card
        // width first, so the portrait mask and the skyline scale together.
        let mut frame = div().absolute().left_0().w_full().overflow_hidden();
        if pin == Pin::Fill {
            frame = frame.top_0().h_full();
        } else {
            let size = picture.size(0);
            frame.style().aspect_ratio = Some(size.width.0 as f32 / size.height.0.max(1) as f32);
            frame = if pin == Pin::Top { frame.top_0() } else { frame.bottom_0() };
        }
        frame.child(
            img(picture).id(key).absolute().inset_0().size_full()
                .rounded_tl(corners.top_left)
                .rounded_tr(corners.top_right)
                .rounded_bl(corners.bottom_left)
                .rounded_br(corners.bottom_right)
                .object_fit(fit(slot)),
        )
    }
}

pub(super) fn sample(i: usize, width: f32, height: f32, play: bool) -> impl IntoElement {
    use gpui::{ease_in_out, Animation, AnimationExt};
    let paint = move |layer: gpui::Div, progress: f32| {
        // Keep the same visible corner curve as the image grows under the rectangular clip.
        let dx = width * 0.02 * progress;
        let dy = height * 0.02 * progress;
        let radius = px(11. + (dx + dy) * 1.7);
        layer.left(px(-dx)).right(px(-dx)).top(px(-dy)).bottom(px(-dy)).child(Art {
            slot: 2,
            i,
            playing: false,
            variant: None,
            key: format!("fx-sample-{i}").into(),
            corners: Corners { top_left: radius, top_right: radius, ..Corners::default() },
            pin: Pin::Fill,
        })
    };
    let layer = div().absolute();
    let picture = if play && crate::navigation::animations_enabled() {
        layer.with_animation(
            ("fx-zoom", i),
            Animation::new(std::time::Duration::from_millis(150)).with_easing(ease_in_out),
            paint,
        ).into_any_element()
    } else {
        paint(layer, 0.).into_any_element()
    };
    div().relative().w_full().h(px(height)).flex_none().rounded_t(px(11.))
        .overflow_hidden().bg(gpui::rgb(0x161728)).child(picture)
}

pub fn frame(choice: Choices, size: f32, play: bool) -> Option<gpui::Div> {
    frame_layer(choice, size, play, size <= 44.)
}

// The editor has an unconstrained sample, unlike a compact chat portrait.
pub(super) fn sample_frame(choice: Choices, size: f32, play: bool) -> Option<gpui::Div> {
    frame_layer(choice, size, play, false)
}

fn frame_layer(choice: Choices, size: f32, play: bool, compact: bool) -> Option<gpui::Div> {
    let i = choice.0[1]?;
    let (left, top, side) = super::geometry::frame(i, size, compact)?;
    Some(
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .size(px(side))
            .child(Art {
                slot: 1,
                i,
                playing: play,
                variant: None,
                key: format!("fx-frame-{i}").into(),
                corners: Corners::default(),
                pin: Pin::Fill,
            }),
    )
}

pub fn avatar(id: i64, size: f32, face: AnyElement, play: bool) -> AnyElement {
    let choice = visible(id);
    let Some(layer) = frame(choice, size, play) else {
        return face;
    };
    div()
        .relative()
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .child(gpui::uniform_scale(face, if size <= 44. { super::portrait_scale(choice) } else { 1. }))
        .child(layer)
        .into_any_element()
}

pub fn mini(choice: Choices, height: f32, dm: bool, play: bool) -> Option<gpui::Div> {
    let radius = if dm { 12. } else { 6. };
    mini_with_corners(choice, height, dm, play, Corners::all(px(radius)))
}

pub(super) fn mini_with_corners(
    choice: Choices, height: f32, dm: bool, play: bool, corners: Corners<Pixels>,
) -> Option<gpui::Div> {
    let i = choice.0[0]?;
    let tone = gpui::rgb(TINT[i]);
    Some(
        div()
            .absolute()
            .inset_0()
            .rounded_tl(corners.top_left).rounded_tr(corners.top_right)
            .rounded_bl(corners.bottom_left).rounded_br(corners.bottom_right)
            .overflow_hidden()
            .bg(gpui::linear_gradient(
                104.,
                gpui::linear_color_stop(crate::theme::alpha(tone, 0.06), 0.),
                gpui::linear_color_stop(crate::theme::alpha(tone, 0.24), 1.),
            ))
            .child(
                div()
                    .absolute()
                    .right_0()
                    // Dimmed a little under the DM timestamp and unread badge, like the web.
                    .when(dm, |art| art.opacity(0.75))
                    .top_0()
                    .h_full()
                    .w(px(height * 164. / 56.))
                    .max_w_full()
                    .child(Art {
                        slot: 0,
                        i,
                        playing: play,
                        variant: None,
                        key: format!("fx-mini-{i}").into(),
                        corners,
                        pin: Pin::Fill,
                    }),
            ),
    )
}

pub fn opening(
    choice: Choices,
    id: i64,
    surface: &'static str,
    replay: u64,
    corners: Corners<Pixels>,
) -> Option<gpui::Div> {
    let i = choice.0[2]?;
    if !super::enabled() {
        return None;
    }
    let scene = super::model::SETS[i][2];
    let floor = floor_motion(scene);
    Some(
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .child(Art {
                slot: 2,
                i,
                playing: true,
                variant: garden_motion(scene, surface),
                key: format!("fx-{surface}-{id}-{i}-{replay}").into(),
                corners,
                pin: if floor.is_some() { Pin::Top } else { Pin::Fill },
            })
            .children(floor.map(|motion| Art {
                slot: 2,
                i,
                playing: true,
                variant: Some(motion),
                key: format!("fx-floor-{surface}-{id}-{i}-{replay}").into(),
                corners,
                pin: Pin::Bottom,
            })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::AnimationDecoder;
    #[test]
    fn every_web_effect_has_a_still_and_distinct_motion_frames() {
        for (i, row) in ART.iter().enumerate() {
            for (slot, effect) in row.iter().enumerate() {
                let key = super::super::model::SETS[i][slot];
                let still = image::load_from_memory(crate::embedded_asset(effect.still).expect(key)).unwrap().into_rgba8();
                assert!(still.pixels().any(|p| p[3] > 0), "{key}");
                let decoder = image::codecs::webp::WebPDecoder::new(std::io::Cursor::new(effect.motion_bytes().expect(key))).unwrap();
                assert!(decoder.has_animation(), "{key}");
                let mut frames = decoder.into_frames();
                let first = frames.next().unwrap().unwrap().into_buffer();
                let middle = frames.nth(30).unwrap().unwrap().into_buffer();
                let (motion_size, poster_size) = match slot {
                    0 => ((328, 112), (328, 112)),
                    1 => ((224, 224), (224, 224)),
                    _ => ((448, 840), (480, 240)),
                };
                assert_eq!(still.dimensions(), poster_size, "picker: {key}");
                assert_eq!(first.dimensions(), motion_size, "motion: {key}");
                assert_eq!(middle.dimensions(), motion_size, "{key}");
                assert!(first.as_raw() != middle.as_raw(), "{key}");
                if slot == 2 {
                    assert!(
                        frames.last().unwrap().unwrap().buffer().pixels().all(|p| p[3] == 0),
                        "{key}"
                    );
                }
            }
        }
    }

    #[test]
    fn garden_branches_reach_both_ends_of_short_and_tall_profiles() {
        for scene in ["petals", "fireflies"] {
            for (surface, height) in [("dm-profile", 1024), ("popover", 528)] {
                let name = garden_motion(scene, surface).unwrap();
                let bytes = crate::embedded_asset(name).unwrap();
                let decoder = image::codecs::webp::WebPDecoder::new(std::io::Cursor::new(bytes)).unwrap();
                let frame = decoder.into_frames().nth(42).unwrap().unwrap().into_buffer();
                assert_eq!(frame.dimensions(), (448, height), "{name}");
                for y in [0, height - 1] {
                    assert!(frame.rows().nth(y as usize).unwrap().any(|p| p[3] > 12), "{name}: row {y}");
                }
            }
        }
        assert!(garden_motion("afterglow", "dm-profile").is_none());
    }

    #[test]
    fn floors_match_their_scene_and_leave_the_upper_edge_open() {
        for (i, set) in super::super::model::SETS.iter().enumerate() {
            let Some(name) = floor_motion(set[2]) else { continue };
            let open = |bytes: &'static [u8]| image::codecs::webp::WebPDecoder::new(std::io::Cursor::new(bytes)).unwrap().into_frames();
            let floor: Vec<_> = open(crate::embedded_asset(name).unwrap()).map(|f| f.unwrap().into_buffer()).collect();
            assert_eq!(floor.len(), open(ART[i][2].motion_bytes().unwrap()).count(), "{name}");
            let held = &floor[floor.len() / 2];
            assert_eq!(held.dimensions(), (448, 238), "{name}");
            assert!(held.rows().next().unwrap().all(|p| p[3] <= 4), "{name}: upper edge");
            assert!(held.rows().nth(230).unwrap().any(|p| p[3] > 60), "{name}: silhouette");
            assert!(floor.last().unwrap().pixels().all(|p| p[3] == 0), "{name}");
        }
        assert!(floor_motion("petals").is_none());
    }

    #[test]
    fn artwork_keeps_its_proportions_in_different_profile_surfaces() {
        use gpui::{point, size, Bounds, DevicePixels};
        for (slot, w, h, boxes) in [
            (2, 448, 840, &[
                (296., 670.), (296., 1240.), (320., 240.), (320., 378.),
                (320., 420.), (380., 640.), (446., 633.), (290., 54.),
            ][..]),
            (2, 448, 528, &[(318., 375.), (318., 482.)][..]),
            (2, 448, 1024, &[(294., 667.), (306., 739.), (294., 900.)][..]),
            (2, 480, 240, &[(132., 62.), (230., 62.)][..]),
            (1, 224, 224, &[(36., 36.), (188., 188.)][..]),
            (0, 328, 112, &[(98., 52.), (128., 44.), (182., 62.)][..]),
        ] {
            for &(width, height) in boxes {
                let bounds = Bounds::new(point(px(0.), px(0.)), size(px(width), px(height)));
                let rect = fit(slot).get_bounds(bounds, size(DevicePixels(w), DevicePixels(h)));
                let aspect = f32::from(rect.size.width) / f32::from(rect.size.height);
                assert!((aspect - w as f32 / h as f32).abs() < 0.001);
                assert!((rect.center().x - px(width / 2.)).abs() < px(0.01));
                assert!((rect.center().y - px(height / 2.)).abs() < px(0.01));
                if slot == 2 {
                    assert!(rect.size.width >= px(width - 0.01));
                    assert!(rect.size.height >= px(height - 0.01));
                    assert!((rect.size.width - px(width)).abs() < px(0.01)
                        || (rect.size.height - px(height)).abs() < px(0.01));
                }
            }
        }
    }

    #[test]
    fn native_player_stops_after_opening_and_releases_its_stream() {
        use std::time::{Duration, Instant};
        let (player, poster) = crate::media::local_motion(ART[0][2].motion_bytes().unwrap(), false).unwrap();
        let start = Instant::now();
        let mut now = start;
        let mut advanced = false;
        loop {
            let frame = player.frame(now, true);
            advanced |= !Arc::ptr_eq(&frame.image, &poster);
            if frame.repaint_after.is_none() {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(10));
            now += Duration::from_millis(55);
            std::thread::sleep(Duration::from_millis(4));
        }
        assert!(advanced);
        assert!(player.frame(now + Duration::from_secs(1), true).repaint_after.is_none());
        drop(player);
        assert!(poster.stream().is_none());
    }

    #[test]
    fn looping_frame_pauses_without_losing_its_position() {
        use std::time::{Duration, Instant};
        let (player, poster) = crate::media::local_motion(ART[0][1].motion_bytes().unwrap(), true).unwrap();
        let start = Instant::now();
        let mut now = start;
        let mut advanced = false;
        for _ in 0..180 {
            let frame = player.frame(now, true);
            assert!(frame.repaint_after.is_some());
            advanced |= !Arc::ptr_eq(&frame.image, &poster);
            now += Duration::from_millis(60);
            std::thread::sleep(Duration::from_millis(4));
        }
        assert!(advanced);
        let paused = player.frame(now, false);
        assert!(paused.repaint_after.is_none());
        let resumed = player.frame(now + Duration::from_secs(30), true);
        assert!(Arc::ptr_eq(&paused.image, &resumed.image));
        assert!(resumed.repaint_after.is_some());
    }
}
