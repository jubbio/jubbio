//! Retained image playback and decorative paint loops. Frames update paint, not the UI tree.
//! Geometry, clipping, z order and input hitboxes stay exactly as produced by the last full draw.
use super::*;
use crate::scene::{PaintOperation, Primitive};
use crate::{AtlasTile, ImageId};
use std::sync::Mutex;

// Normalized coordinates belong to a single painted instance. The next
// frame may occupy a different atlas tile, even when the source is shared.
#[derive(Clone, Copy)]
pub(super) struct ImageCrop {
    pub(super) left: f32,
    pub(super) top: f32,
    pub(super) width: f32,
    pub(super) height: f32,
}

impl ImageCrop {
    pub(super) fn apply(self, tile: &mut AtlasTile) {
        let bounds = &mut tile.bounds;
        let width = bounds.size.width.0 as f32;
        let height = bounds.size.height.0 as f32;
        let w = ((self.width * width).round() as i32).max(1);
        let h = ((self.height * height).round() as i32).max(1);
        bounds.origin.x.0 += ((self.left * width).round() as i32).min(bounds.size.width.0 - w);
        bounds.origin.y.0 += ((self.top * height).round() as i32).min(bounds.size.height.0 - h);
        bounds.size.width.0 = w;
        bounds.size.height.0 = h;
    }
}

#[derive(Clone)]
pub(crate) struct ImagePlayback {
    state: Arc<Mutex<Playback>>,
    crop: Option<ImageCrop>,
    pub(crate) play_during_scroll: bool,
}

struct Playback {
    source: Arc<RenderImage>,
    image: Arc<RenderImage>,
    frame: usize,
    last_frame: Instant,
    next_frame: Option<Instant>,
    sampled_id: Option<ImageId>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        self as gpui, Context, ImageStream, IntoElement, Render, StreamFrame, TestAppContext, canvas, div, img,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Stream {
        frames: [Arc<RenderImage>; 2],
        samples: AtomicUsize,
    }
    impl ImageStream for Stream {
        fn frame(&self, _: Instant, playing: bool) -> StreamFrame {
            let index = self.samples.fetch_add(1, Ordering::SeqCst);
            StreamFrame {
                image: self.frames[index % 2].clone(),
                repaint_after: playing.then_some(Duration::from_millis(20)),
            }
        }
    }
    fn still(value: u8) -> Arc<RenderImage> {
        Arc::new(RenderImage::new(vec![image::Frame::new(image::RgbaImage::from_pixel(
            4,
            4,
            image::Rgba([value, 0, 0, 255]),
        ))]))
    }

    #[test]
    fn scroll_playback_still_requires_an_active_window() {
        let mut animation = ImagePlayback::new(still(10), Instant::now());
        assert!(animation.can_play(true, false));
        assert!(!animation.can_play(true, true));
        animation.play_during_scroll = true;
        assert!(animation.can_play(true, true));
        assert!(!animation.can_play(false, true));
        assert!(!animation.can_play(false, false));
    }

    struct ClippedImage {
        playback: ImagePlayback,
        offset: Pixels,
    }

    impl Render for ClippedImage {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let playback = self.playback.clone();
            let offset = self.offset;
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        window.with_subtree_scale(
                            crate::ScaleTransform {
                                factor: 1.0,
                                offset: crate::point(offset, px(0.0)),
                            },
                            |window| {
                                window
                                    .paint_image_playback(bounds, Corners::default(), playback, false)
                                    .unwrap();
                            },
                        );
                    });
                },
            )
            .size(px(32.0))
        }
    }

    #[gpui::test]
    fn clipped_stream_is_sampled_only_when_its_transformed_bounds_are_visible(
        cx: &mut TestAppContext,
    ) {
        let stream = Arc::new(Stream {
            frames: [still(20), still(200)],
            samples: AtomicUsize::new(0),
        });
        let source: Arc<dyn ImageStream> = stream.clone();
        let image = Arc::new(
            RenderImage::new(vec![image::Frame::new(image::RgbaImage::new(4, 4))])
                .with_stream(Arc::downgrade(&source)),
        );
        let (view, cx) = cx.add_window_view(|_, _| ClippedImage {
            playback: ImagePlayback::new(image, Instant::now()),
            offset: px(32.0),
        });
        cx.update(|window, cx| {
            window.draw(cx).clear();
            assert!(window.rendered_frame.scene.image_animations.is_empty());
            assert!(window.image_animations.textures.is_empty());
        });
        assert_eq!(stream.samples.load(Ordering::SeqCst), 0);

        view.update(cx, |view, cx| {
            view.offset = px(31.0);
            cx.notify();
        });
        cx.update(|window, cx| {
            window.draw(cx).clear();
            assert_eq!(window.rendered_frame.scene.image_animations.len(), 1);
            assert_eq!(window.rendered_frame.scene.polychrome_sprites.len(), 1);
        });
        let visible_samples = stream.samples.load(Ordering::SeqCst);
        assert!(visible_samples > 0);

        view.update(cx, |view, cx| {
            view.offset = px(32.0);
            cx.notify();
        });
        cx.update(|window, cx| {
            window.draw(cx).clear();
            window.advance_image_animations(Instant::now() + Duration::from_secs(1));
            assert!(window.rendered_frame.scene.image_animations.is_empty());
            assert!(window.image_animations.textures.is_empty());
        });
        assert_eq!(stream.samples.load(Ordering::SeqCst), visible_samples);
    }

    struct Root {
        image: Arc<RenderImage>,
        renders: Arc<AtomicUsize>,
        paints: Arc<AtomicUsize>,
        show: bool,
    }

    #[cfg(target_os = "windows")]
    #[gpui::test]
    fn live_planar_video_updates_only_its_surface_and_releases_buffers(cx: &mut TestAppContext) {
        #[derive(Debug)]
        struct Planes([u8; 16]);
        impl crate::PlanarImage for Planes {
            fn dimensions(&self) -> (u32, u32) { (4, 4) }
            fn planes(&self) -> [(&[u8], u32); 3] { [(&self.0, 4), (&[128; 4], 2), (&[128; 4], 2)] }
            fn to_bgra(&self) -> Vec<u8> { panic!("GPU video paint must not expand planes to BGRA") }
        }
        let planes: Arc<dyn crate::PlanarImage> = Arc::new(Planes([90; 16]));
        let lifetime = Arc::downgrade(&planes);
        let stream = Arc::new(Stream {
            frames: [Arc::new(RenderImage::from_planar(42, planes.clone())), Arc::new(RenderImage::from_planar(42, planes.clone()))],
            samples: AtomicUsize::new(0),
        });
        let source: Arc<dyn ImageStream> = stream.clone();
        let poster = RenderImage::from_planar(42, planes).with_stream(Arc::downgrade(&source));
        let image = Arc::new(poster.mirrored_planar().unwrap());
        drop(poster);
        let renders = Arc::new(AtomicUsize::new(0));
        let paints = Arc::new(AtomicUsize::new(0));
        let (view, cx) = cx.add_window_view(|_, _| Root { image, renders: renders.clone(), paints: paints.clone(), show: true });
        cx.update(|window, cx| { window.draw(cx).clear(); });
        let before = (renders.load(Ordering::SeqCst), paints.load(Ordering::SeqCst));
        cx.update(|window, _| {
            let geometry = window.rendered_frame.scene.surfaces[0].bounds;
            let mut now = Instant::now() + Duration::from_secs(1);
            for _ in 0..40 {
                let previous = window.rendered_frame.scene.surfaces[0].image.id;
                // The video keeps playing even when only live video is allowed (background / reduced motion).
                window.advance_image_animations_filtered(now, true);
                assert_ne!(window.rendered_frame.scene.surfaces[0].image.id, previous);
                assert!(window.rendered_frame.scene.surfaces[0].image.planar().unwrap().mirrored);
                assert_eq!(window.rendered_frame.scene.surfaces[0].bounds, geometry);
                assert!(window.image_animations.textures.is_empty());
                now += Duration::from_millis(30);
            }
        });
        assert_eq!(before, (renders.load(Ordering::SeqCst), paints.load(Ordering::SeqCst)));
        view.update(cx, |view, cx| { view.show = false; view.image = still(0); cx.notify(); });
        cx.update(|window, cx| { window.draw(cx).clear(); assert!(window.rendered_frame.scene.surfaces.is_empty()); });
        drop(source); drop(stream);
        assert!(lifetime.upgrade().is_none(), "hiding video releases the retained plane buffers");
    }
    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.renders.fetch_add(1, Ordering::SeqCst);
            let paints = self.paints.clone();
            div()
                .size_full()
                .child(
                    canvas(
                        |_, _, _| (),
                        move |_, _, _, _| {
                            paints.fetch_add(1, Ordering::SeqCst);
                        },
                    )
                    .size(px(20.0)),
                )
                .when(self.show, |root| {
                    use crate::StyledImage;
                    let picture = img(self.image.clone()).id("animation");
                    if self.image.planar().is_some() {
                        root.child(picture.size(px(32.0)))
                    } else {
                        // Mirror an absolute profile overlay. The host, not the
                        // intrinsic aspect ratio of the image, owns the viewport.
                        root.child(
                            div().relative().w(px(32.0)).h(px(16.0)).overflow_hidden().child(
                                picture.absolute().inset_0().size_full().object_fit(crate::ObjectFit::Cover),
                            ),
                        )
                    }
                })
        }
    }

    #[gpui::test]
    fn streamed_frames_do_not_rebuild_or_repaint_static_ui(cx: &mut TestAppContext) {
        let stream = Arc::new(Stream {
            frames: [still(20), still(200)],
            samples: AtomicUsize::new(0),
        });
        let source: Arc<dyn ImageStream> = stream.clone();
        let image = Arc::new(
            RenderImage::new(vec![image::Frame::new(image::RgbaImage::new(4, 4))]).with_stream(Arc::downgrade(&source)),
        );
        let source_lifetime = Arc::downgrade(&image);
        let renders = Arc::new(AtomicUsize::new(0));
        let paints = Arc::new(AtomicUsize::new(0));
        let (view, cx) = cx.add_window_view(|_, _| Root {
            image,
            renders: renders.clone(),
            paints: paints.clone(),
            show: true,
        });
        cx.update(|window, cx| {
            window.draw(cx).clear();
        });
        let before = (renders.load(Ordering::SeqCst), paints.load(Ordering::SeqCst));
        cx.update(|window, _| {
            assert_eq!(window.rendered_frame.scene.image_animations.len(), 1);
            let sprite = window.rendered_frame.scene.polychrome_sprites[0].clone();
            let mut now = Instant::now() + Duration::from_secs(1);
            let mut replayed = crate::scene::Scene::default();
            replayed.replay(0..window.rendered_frame.scene.len(), &window.rendered_frame.scene);
            replayed.finish();
            assert_eq!(replayed.image_animations.len(), 1, "cached scene replay keeps playback");
            // A 4x4 frame covering a 32x16 box uses only the middle two rows.
            assert_eq!(sprite.tile.bounds.size, size(crate::DevicePixels(4), crate::DevicePixels(2)),
                "expected the center crop in {:?}", sprite.bounds);
            window.rendered_frame.scene = replayed;
            for _ in 0..40 {
                window.advance_image_animations(now);
                let tile = &window.rendered_frame.scene.polychrome_sprites[0].tile;
                assert_eq!(tile.bounds, sprite.tile.bounds, "a new frame must keep the crop");
                window.clean_image_animation_textures();
                now += Duration::from_millis(30);
            }
            let after = &window.rendered_frame.scene.polychrome_sprites[0];
            assert_eq!(sprite.bounds, after.bounds);
            assert_eq!(sprite.content_mask, after.content_mask);
            assert_eq!(sprite.order, after.order);
            assert!(!window.invalidator.is_dirty());
            assert!(window.image_animations.textures.len() <= 1);
        });
        assert!(stream.samples.load(Ordering::SeqCst) >= 40);
        assert_eq!(before, (renders.load(Ordering::SeqCst), paints.load(Ordering::SeqCst)));
        view.update(cx, |view, cx| {
            view.image = still(90);
            cx.notify();
        });
        cx.update(|window, cx| {
            window.draw(cx).clear();
            assert!(window.rendered_frame.scene.image_animations.is_empty());
            assert!(window.image_animations.textures.is_empty());
            assert!(source_lifetime.upgrade().is_none(), "switching to a poster must release the animation source");
        });
        view.update(cx, |view, cx| {
            view.show = false;
            cx.notify();
        });
        cx.update(|window, cx| {
            window.draw(cx).clear();
            assert!(window.rendered_frame.scene.image_animations.is_empty());
            assert!(window.image_animations.textures.is_empty());
        });
    }

    #[test]
    fn legacy_frames_keep_timing_and_pause_without_advancing() {
        let frames = (0..3)
            .map(|value| {
                image::Frame::from_parts(
                    image::RgbaImage::from_pixel(4, 4, image::Rgba([value, 0, 0, 255])),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(50, 1),
                )
            })
            .collect::<Vec<_>>();
        let now = Instant::now();
        let animation = ImagePlayback::new(Arc::new(RenderImage::new(frames)), now);
        assert_eq!(animation.sample(now, true).1, 0);
        assert_eq!(animation.sample(now + Duration::from_millis(51), true).1, 1);
        assert_eq!(animation.sample(now + Duration::from_secs(2), false).1, 1);
        assert!(animation.deadline().is_none());
        assert_eq!(animation.sample(now + Duration::from_millis(2010), true).1, 1);
        assert_eq!(animation.sample(now + Duration::from_millis(2051), true).1, 2);
    }

    #[test]
    fn in_memory_animation_keeps_browser_timing_across_late_paints() {
        let frames = [10, 20, 40].map(|ms| {
            image::Frame::from_parts(
                image::RgbaImage::new(2, 2),
                0, 0,
                image::Delay::from_numer_denom_ms(ms, 1),
            )
        });
        let start = Instant::now();
        let animation = ImagePlayback::new(Arc::new(RenderImage::new(frames.to_vec())), start);
        for (ms, index, due) in [(0, 0, 100), (99, 0, 100), (112, 1, 120), (127, 2, 160), (291, 2, 320)] {
            assert_eq!(animation.sample(start + Duration::from_millis(ms), true).1, index);
            assert_eq!(animation.deadline(), Some(start + Duration::from_millis(due)));
        }
        assert_eq!(animation.sample(start + Duration::from_secs(90), true).1, 2);
    }

    struct PulseRoot {
        renders: Arc<AtomicUsize>,
        paints: Arc<AtomicUsize>,
    }
    impl Render for PulseRoot {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.renders.fetch_add(1, Ordering::SeqCst);
            let paints = self.paints.clone();
            div()
                .size_full()
                .child(
                    canvas(
                        |_, _, _| (),
                        move |_, _, _, _| {
                            paints.fetch_add(1, Ordering::SeqCst);
                        },
                    )
                    .size(px(20.0)),
                )
                .child(div().size(px(24.0)).bg(crate::white()))
                .child(crate::paint_animation(
                    "pulse",
                    div().size(px(24.0)).bg(crate::white()),
                    crate::PaintAnimation::Pulse {
                        duration: Duration::from_secs(2),
                        min_opacity: 0.5,
                    },
                ))
        }
    }
    #[gpui::test]
    fn decorative_loop_reuses_static_paint_and_layout(cx: &mut TestAppContext) {
        let renders = Arc::new(AtomicUsize::new(0));
        let paints = Arc::new(AtomicUsize::new(0));
        let (_, cx) = cx.add_window_view(|_, _| PulseRoot {
            renders: renders.clone(),
            paints: paints.clone(),
        });
        cx.update(|window, cx| {
            window.draw(cx).clear();
        });
        let before = (renders.load(Ordering::SeqCst), paints.load(Ordering::SeqCst));
        cx.update(|window, _| {
            assert_eq!(window.rendered_frame.scene.paint_animations.len(), 1);
            let static_quad = window.rendered_frame.scene.quads[0].clone();
            let animated_quad = window.rendered_frame.scene.quads[1].clone();
            let mut replayed = crate::scene::Scene::default();
            replayed.replay(0..window.rendered_frame.scene.len(), &window.rendered_frame.scene);
            replayed.finish();
            assert_eq!(replayed.paint_animations.len(), 1);
            window.rendered_frame.scene = replayed;
            window.advance_image_animations(Instant::now() + Duration::from_secs(1));
            assert_eq!(window.rendered_frame.scene.quads[0].bounds, static_quad.bounds);
            assert_eq!(window.rendered_frame.scene.quads[0].background, static_quad.background);
            assert_eq!(window.rendered_frame.scene.quads[1].bounds, animated_quad.bounds);
            assert_ne!(
                window.rendered_frame.scene.quads[1].background,
                animated_quad.background
            );
            assert!(!window.invalidator.is_dirty());
        });
        assert_eq!(before, (renders.load(Ordering::SeqCst), paints.load(Ordering::SeqCst)));
    }
}

impl ImagePlayback {
    pub(crate) fn new(source: Arc<RenderImage>, now: Instant) -> Self {
        let state = Arc::new(Mutex::new(Playback {
            image: source.clone(),
            source,
            frame: 0,
            last_frame: now,
            next_frame: None,
            sampled_id: None,
        }));
        Self { state, crop: None, play_during_scroll: false }
    }

    fn can_play(&self, active: bool, scrolling: bool) -> bool {
        (active && (!scrolling || self.play_during_scroll)) || self.is_live_video()
    }

    pub(crate) fn source_id(&self) -> ImageId {
        self.state.lock().unwrap().source.id
    }

    fn deadline(&self) -> Option<Instant> {
        self.state.lock().unwrap().next_frame
    }

    fn is_live_video(&self) -> bool {
        let state = self.state.lock().unwrap();
        state.source.planar().is_some() && state.source.stream().is_some()
    }

    pub(crate) fn sample(&self, now: Instant, playing: bool) -> (Arc<RenderImage>, usize) {
        let mut state = self.state.lock().unwrap();
        if let Some(stream) = state.source.stream() {
            let sample = stream.frame(now, playing);
            if state.sampled_id != Some(sample.image.id) {
                state.sampled_id = Some(sample.image.id);
                state.image = if state.source.planar().is_some_and(|frame| frame.mirrored) {
                    sample.image.mirrored_planar().map(Arc::new).unwrap_or(sample.image)
                } else { sample.image };
            }
            state.frame = 0;
            state.next_frame = sample
                .repaint_after
                .filter(|_| playing)
                .map(|delay| now + delay.max(Duration::from_millis(1)));
        } else if playing && state.source.frame_count() > 1 {
            let mut duration = crate::image_frame_duration(state.source.delay(state.frame));
            // Keep the encoded timeline across late paints. Bound catch-up
            // after a hidden window resumes, as for streamed images.
            if now.saturating_duration_since(state.last_frame) >= duration + Duration::from_millis(300) {
                state.last_frame = now;
            }
            while now.saturating_duration_since(state.last_frame) >= duration {
                state.last_frame += duration;
                state.frame = (state.frame + 1) % state.source.frame_count();
                duration = crate::image_frame_duration(state.source.delay(state.frame));
            }
            state.next_frame = Some(state.last_frame + duration);
        } else {
            state.last_frame = now;
            state.next_frame = None;
        }
        (state.image.clone(), state.frame)
    }
}

#[derive(Default)]
pub(super) struct ImageAnimations {
    task: Option<(Instant, Task<()>)>,
    frame_requested: bool,
    // Stream frames are single-use atlas uploads. Keep only textures referenced by the current scene.
    textures: FxHashMap<ImageId, (Arc<RenderImage>, AtlasTile)>,
}

impl Window {
    pub(crate) fn paint_image_playback(
        &mut self,
        bounds: Bounds<Pixels>,
        radii: Corners<Pixels>,
        mut playback: ImagePlayback,
        grayscale: bool,
    ) -> Result<()> {
        self.invalidator.debug_assert_paint();
        let Some(bounds) = self.image_paint_bounds(bounds) else {
            return Ok(());
        };
        // Paint can precede the first focus event. Seed the initial deadline
        // here and let the scheduler decide whether the window can advance it.
        let playing = !self.image_animations_paused() || playback.play_during_scroll || playback.is_live_video();
        let (image, frame) = playback.sample(Instant::now(), playing);
        let start = self.next_frame.scene.len();
        playback.crop = self.paint_image_with_bounds(bounds, radii, image.clone(), frame, grayscale)?;
        if self.next_frame.scene.len() > start {
            let index = self.next_frame.scene.len() - 1;
            if let PaintOperation::Primitive(Primitive::PolychromeSprite(sprite)) =
                &self.next_frame.scene.paint_operations[index]
            {
                if image.id != playback.source_id() {
                    self.image_animations
                        .textures
                        .insert(image.id, (image, sprite.tile.clone()));
                }
                self.next_frame.scene.image_animations.insert(index, playback);
            } else if matches!(&self.next_frame.scene.paint_operations[index], PaintOperation::Primitive(Primitive::Surface(_))) {
                self.next_frame.scene.image_animations.insert(index, playback);
            }
        }
        Ok(())
    }

    fn clean_image_animation_textures(&mut self) {
        if self.image_animations.textures.is_empty() {
            return;
        }
        let live: FxHashSet<_> = self
            .rendered_frame
            .scene
            .polychrome_sprites
            .iter()
            .map(|sprite| (sprite.tile.texture_id, sprite.tile.tile_id.0))
            .collect();
        let retired: Vec<_> = self
            .image_animations
            .textures
            .iter()
            .filter(|(_, (_, tile))| !live.contains(&(tile.texture_id, tile.tile_id.0)))
            .map(|(id, _)| *id)
            .collect();
        for id in retired {
            if let Some((image, _)) = self.image_animations.textures.remove(&id) {
                let _ = self.drop_image(image);
            }
        }
    }

    pub(super) fn schedule_image_animations(&mut self, cx: &App) {
        self.clean_image_animation_textures();
        let active = self.active.get();
        let scrolling = self.image_animations_paused();
        let image_deadline = self
            .rendered_frame
            .scene
            .image_animations
            .values()
            .filter(|animation| animation.can_play(active, scrolling))
            .filter_map(ImagePlayback::deadline)
            .min();
        // JUBBIO PATCH: motions follow the display. A timer's uneven steps are visible as judder.
        let now = Instant::now();
        let moving = self.rendered_frame.scene.paint_animations.values().any(|animation| animation.moving(now));
        if moving && !std::mem::replace(&mut self.image_animations.frame_requested, true) {
            self.on_next_frame(|window, cx| {
                window.image_animations.frame_requested = false;
                // A pending draw samples the motions itself and schedules the next step.
                if !window.invalidator.is_dirty() {
                    window.advance_image_animations(Instant::now());
                    window.schedule_image_animations(cx);
                }
            });
        }
        let paint_deadline = (active && !scrolling && !moving
            && self.rendered_frame.scene.paint_animations.values().any(|animation| animation.loops()))
            .then(|| Instant::now() + Duration::from_millis(16));
        let Some(deadline) = image_deadline.into_iter().chain(paint_deadline).min() else {
            self.image_animations.task = None;
            return;
        };
        if self
            .image_animations
            .task
            .as_ref()
            .is_some_and(|(scheduled, _)| *scheduled == deadline)
        {
            return;
        }
        let delay = deadline
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(1));
        let task = self.spawn(cx, async move |cx| {
            cx.background_executor().timer(delay).await;
            let _ = cx.update(|window, cx| {
                window.image_animations.task = None;
                // A pending resize/data/input draw owns the next scene. Never update stale geometry.
                if window.invalidator.is_dirty() {
                    return;
                }
                if window.active.get() && !window.image_animations_paused() {
                    window.advance_image_animations(Instant::now());
                } else {
                    window.advance_image_animations_filtered(Instant::now(), true);
                }
                window.schedule_image_animations(cx);
            });
        });
        self.image_animations.task = Some((deadline, task));
    }

    pub(super) fn advance_image_animations(&mut self, now: Instant) {
        self.advance_image_animations_filtered(now, false);
    }

    fn advance_image_animations_filtered(&mut self, now: Instant, restricted: bool) {
        let bindings: Vec<_> = self
            .rendered_frame
            .scene
            .image_animations
            .iter()
            .filter(|(_, animation)| !restricted || animation.can_play(self.active.get(), true))
            .filter(|(_, animation)| animation.deadline().is_some_and(|deadline| now >= deadline))
            .map(|(index, animation)| (*index, animation.clone()))
            .collect();
        let mut changed = false;
        for (index, animation) in bindings {
            let (image, frame) = animation.sample(now, true);
            #[cfg(target_os = "windows")]
            if let PaintOperation::Primitive(Primitive::Surface(surface)) = &mut self.rendered_frame.scene.paint_operations[index] {
                if surface.image.id != image.id { surface.image = image; changed = true; }
                continue;
            }
            let params = RenderImageParams {
                image_id: image.id,
                frame_index: frame,
            };
            let tile = self.sprite_atlas.get_or_insert_with(&params.into(), &mut || {
                Ok(Some((
                    image.size(frame),
                    Cow::Borrowed(image.as_bytes(frame).expect("valid animation frame")),
                )))
            });
            let Ok(Some(mut tile)) = tile else { continue };
            if let Some(crop) = animation.crop {
                crop.apply(&mut tile);
            }
            if let PaintOperation::Primitive(Primitive::PolychromeSprite(sprite)) =
                &mut self.rendered_frame.scene.paint_operations[index]
            {
                if sprite.tile != tile {
                    sprite.tile = tile.clone();
                    changed = true;
                }
                if image.id != animation.source_id() {
                    self.image_animations.textures.insert(image.id, (image, tile));
                }
            }
        }
        let paint_bindings: Vec<_> = self
            .rendered_frame
            .scene
            .paint_animations
            .iter()
            .filter(|_| !restricted)
            .map(|(index, animation)| (*index, animation.clone()))
            .collect();
        for (index, animation) in &paint_bindings {
            let mut primitive = animation.sample(now);
            // A pulse may contain an animated picture; retain the image clock's newest texture.
            if let (
                Primitive::PolychromeSprite(next),
                PaintOperation::Primitive(Primitive::PolychromeSprite(current)),
            ) = (&mut primitive, &self.rendered_frame.scene.paint_operations[*index])
            {
                next.tile = current.tile.clone();
            }
            self.rendered_frame.scene.paint_operations[*index] = PaintOperation::Primitive(primitive);
            changed = true;
        }
        if changed {
            // Image frames change one primitive kind. Preserve all other sorted GPU batches
            // unless a paint animation also updates them.
            let scene = &mut self.rendered_frame.scene;
            if paint_bindings.is_empty() {
                scene.refresh_polychrome_sprites();
                scene.refresh_surfaces();
            } else {
                scene.polychrome_sprites.clear();
                scene.shadows.clear();
                scene.quads.clear();
                scene.paths.clear();
                scene.underlines.clear();
                scene.monochrome_sprites.clear();
                scene.surfaces.clear();
                for operation in &scene.paint_operations {
                    if let PaintOperation::Primitive(primitive) = operation {
                        match primitive {
                            Primitive::Shadow(p) => scene.shadows.push(p.clone()),
                            Primitive::Quad(p) => scene.quads.push(p.clone()),
                            Primitive::Path(p) => scene.paths.push(p.clone()),
                            Primitive::Underline(p) => scene.underlines.push(p.clone()),
                            Primitive::MonochromeSprite(p) => scene.monochrome_sprites.push(p.clone()),
                            Primitive::PolychromeSprite(p) => scene.polychrome_sprites.push(p.clone()),
                            Primitive::Surface(p) => scene.surfaces.push(p.clone()),
                        }
                    }
                }
                scene.finish();
            }
            self.needs_present.set(true);
            self.invalidator.request_frame();
        }
    }
}
