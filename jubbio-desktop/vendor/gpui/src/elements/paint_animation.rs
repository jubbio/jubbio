//! Paint-only loops for decorative content. They retain layout and input geometry and must not
//! wrap controls whose hitboxes need to move, native surfaces, or deferred overlays.
use crate::scene::{PaintOperation, Primitive};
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
    animation: PaintAnimation,
    started: Instant,
    scale: f32,
}

impl PaintPlayback {
    pub(crate) fn sample(&self, now: Instant) -> Primitive {
        let duration = match self.animation {
            PaintAnimation::Spin(d)
            | PaintAnimation::Pulse { duration: d, .. }
            | PaintAnimation::TrianglePulse { duration: d, .. }
            | PaintAnimation::Bounce { duration: d, .. } => d,
        }
        .as_secs_f32()
        .max(0.001);
        let phase = (now.saturating_duration_since(self.started).as_secs_f32() / duration).fract();
        let mut primitive = self.base.clone();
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
                match &mut primitive {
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
        for index in start..window.next_frame.scene.len() {
            if let PaintOperation::Primitive(primitive) = &window.next_frame.scene.paint_operations[index] {
                if matches!(primitive, Primitive::Surface(_)) {
                    continue;
                }
                window.next_frame.scene.paint_animations.insert(
                    index,
                    Arc::new(PaintPlayback {
                        base: primitive.clone(),
                        animation: self.animation,
                        started,
                        scale,
                    }),
                );
            }
        }
    }
}
