//! Paint-only loops for decorative content. They retain layout and input geometry and must not
//! wrap controls whose hitboxes need to move, native surfaces, or deferred overlays.
use crate::scene::Primitive;
use crate::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels,
    Window,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// A repeating decorative effect that does not invalidate its containing view.
#[derive(Clone, Copy)]
pub enum PaintAnimation {
    /// Rotate monochrome SVG sprites around their own center.
    Spin(Duration),
    /// Fade between `min_opacity` and full opacity.
    Pulse {
        /// Length of one complete cycle.
        duration: Duration,
        /// Lowest opacity, clamped to 0..=1.
        min_opacity: f32,
    },
    /// Fade with a linear triangle wave.
    TrianglePulse {
        /// Length of one complete cycle.
        duration: Duration,
        /// Lowest opacity, clamped to 0..=1.
        min_opacity: f32,
    },
    /// Move decorative pixels vertically; layout and hitboxes remain stationary.
    Bounce {
        /// Length of one complete cycle.
        duration: Duration,
        /// Maximum upward movement in logical pixels.
        height: f32,
        /// Cycle offset, with 1.0 representing a complete cycle.
        phase: f32,
    },
}

/// Animate retained paint without rebuilding or laying out the surrounding UI each frame.
pub fn paint_animation(
    id: impl Into<ElementId>,
    child: impl IntoElement,
    animation: PaintAnimation,
) -> PaintAnimationElement {
    PaintAnimationElement {
        id: id.into(),
        child: Some(child.into_any_element()),
        animation,
    }
}

/// An isolated decorative paint loop. Use [`paint_animation`] to construct it.
pub struct PaintAnimationElement {
    id: ElementId,
    child: Option<AnyElement>,
    animation: PaintAnimation,
}

#[derive(Clone)]
pub(crate) struct PaintPlayback {
    pub(crate) base: Primitive,
    /// Innermost first.
    effects: Vec<PaintEffect>,
}

#[derive(Clone)]
pub(crate) enum PaintEffect {
    Loop(Loop),
    Motion(super::paint_motion::Motion),
    Fade(super::paint_motion::Fade),
}

impl PaintPlayback {
    pub(crate) fn sample(&self, now: Instant) -> Primitive {
        let mut primitive = self.base.clone();
        for effect in &self.effects {
            match effect {
                PaintEffect::Loop(effect) => primitive = effect.sample(primitive, now),
                PaintEffect::Motion(motion) => motion.apply(&mut primitive, now),
                PaintEffect::Fade(fade) => fade.apply(&mut primitive),
            }
        }
        primitive
    }
    /// A running loop, which a coarse timer may drive.
    pub(crate) fn loops(&self) -> bool {
        self.effects.iter().any(|effect| matches!(effect, PaintEffect::Loop(_)))
    }
    /// A motion that needs every frame of the display.
    pub(crate) fn moving(&self, now: Instant) -> bool {
        self.effects.iter().any(|effect| matches!(effect, PaintEffect::Motion(motion) if motion.moving(now)))
    }
}

/// Adds an effect around everything painted since `start`.
pub(crate) fn attach(window: &mut Window, start: usize, effect: PaintEffect) {
    let scene = &mut window.next_frame.scene;
    for index in start..scene.len() {
        let Some(primitive) = super::paint_motion::is_primitive(&scene.paint_operations[index]) else {
            continue;
        };
        let base = primitive.clone();
        let playback = scene.paint_animations.entry(index)
            .or_insert_with(|| Arc::new(PaintPlayback { base, effects: Vec::new() }));
        Arc::make_mut(playback).effects.push(effect.clone());
    }
}

/// Multiplies the opacity of a primitive.
pub(crate) fn fade(primitive: &mut Primitive, opacity: f32) {
    if opacity == 1. {
        return;
    }
    match primitive {
        Primitive::Shadow(p) => p.color = p.color.opacity(opacity),
        Primitive::Quad(p) => {
            p.background = p.background.opacity(opacity);
            p.border_color = p.border_color.opacity(opacity);
        }
        Primitive::Path(p) => p.color = p.color.opacity(opacity),
        Primitive::Underline(p) => p.color = p.color.opacity(opacity),
        Primitive::MonochromeSprite(p) => p.color = p.color.opacity(opacity),
        Primitive::PolychromeSprite(p) => p.opacity *= opacity,
        Primitive::Surface(_) => {}
    }
}

#[derive(Clone)]
pub(crate) struct Loop {
    animation: PaintAnimation,
    started: Instant,
    scale: f32,
}

impl Loop {
    fn sample(&self, mut primitive: Primitive, now: Instant) -> Primitive {
        let duration = match self.animation {
            PaintAnimation::Spin(d)
            | PaintAnimation::Pulse { duration: d, .. }
            | PaintAnimation::TrianglePulse { duration: d, .. }
            | PaintAnimation::Bounce { duration: d, .. } => d,
        }
        .as_secs_f32()
        .max(0.001);
        let phase = (now.saturating_duration_since(self.started).as_secs_f32() / duration).fract();
        match self.animation {
            PaintAnimation::Spin(_) => {
                if let Primitive::MonochromeSprite(sprite) = &mut primitive {
                    let center = sprite.bounds.center();
                    let center = sprite
                        .transformation
                        .apply(crate::point(crate::px(center.x.0), crate::px(center.y.0)));
                    let center = crate::point(crate::ScaledPixels(center.x.0), crate::ScaledPixels(center.y.0));
                    let negative = crate::point(crate::ScaledPixels(-center.x.0), crate::ScaledPixels(-center.y.0));
                    sprite.transformation = crate::TransformationMatrix::unit()
                        .translate(center)
                        .rotate(crate::radians(phase * std::f32::consts::TAU))
                        .translate(negative)
                        .compose(sprite.transformation);
                }
            }
            PaintAnimation::Bounce {
                height, phase: offset, ..
            } => {
                let y = -height * (std::f32::consts::PI * (phase + offset).fract()).sin() * self.scale;
                primitive =
                    primitive.uniformly_scaled(1.0, crate::point(crate::ScaledPixels(0.0), crate::ScaledPixels(y)));
            }
            PaintAnimation::Pulse { min_opacity, .. } | PaintAnimation::TrianglePulse { min_opacity, .. } => {
                let min = min_opacity.clamp(0.0, 1.0);
                let wave = if matches!(self.animation, PaintAnimation::TrianglePulse { .. }) {
                    (2.0 * phase - 1.0).abs()
                } else {
                    0.5 + 0.5 * (phase * std::f32::consts::TAU).cos()
                };
                let opacity = min + (1.0 - min) * wave;
                fade(&mut primitive, opacity);
            }
        }
        primitive
    }
}

impl IntoElement for PaintAnimationElement {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for PaintAnimationElement {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }
    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }
    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let mut child = self.child.take().expect("layout once");
        (child.request_layout(window, cx), child)
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        child: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        child.prepaint(window, cx);
    }
    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        child: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let started = window.with_element_state(id.unwrap(), |state: Option<Instant>, _| {
            let started = state.unwrap_or_else(Instant::now);
            (started, started)
        });
        let start = window.next_frame.scene.len();
        child.paint(window, cx);
        let scale = window.scale_factor() * window.subtree_scale.factor;
        attach(window, start, PaintEffect::Loop(Loop { animation: self.animation, started, scale }));
    }
}
