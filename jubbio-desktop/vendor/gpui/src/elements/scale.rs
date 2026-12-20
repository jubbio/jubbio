//! Uniform subtree scaling, adapted from the transform-group approach in
//! https://github.com/zed-industries/zed/discussions/53306.
//! Layout remains unchanged; paint, clip rectangles and hitboxes share the same transform.
mod transform;
mod motion;
mod feedback;
pub(crate) use motion::Motion as PressMotion;
pub(crate) use feedback::{PressFeedback, press_candidate};
use crate::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels,
    Window,
};
pub(crate) use transform::ScaleTransform;

/// Scale a subtree around its centre without relaying out its contents.
/// Positive, finite factors only. This lightweight path is intended for small UI transitions;
/// it reuses existing glyph textures instead of creating an atlas entry per animation frame.
pub fn uniform_scale(child: impl IntoElement, factor: f32) -> UniformScale {
    UniformScale {
        child: child.into_any_element(),
        translation_y: Pixels::ZERO,
        factor: if factor.is_finite() && factor > 0.0 {
            factor
        } else {
            1.0
        },
    }
}

/// A layout-preserving uniform visual transform around a subtree's centre.
pub struct UniformScale {
    child: AnyElement,
    factor: f32,
    translation_y: Pixels,
}

impl UniformScale {
    /// Translate after scaling, keeping layout unchanged and hitboxes aligned with paint.
    pub fn translate_y(mut self, offset: Pixels) -> Self {
        self.translation_y = offset;
        self
    }

    fn transform(&self, bounds: Bounds<Pixels>) -> ScaleTransform {
        let mut transform = ScaleTransform::around(bounds.center(), self.factor);
        transform.offset.y += self.translation_y;
        transform
    }

    /// JUBBIO PATCH: replace the factor (lets `with_animation` drive a scale-in/out).
    pub fn factor(mut self, factor: f32) -> Self {
        self.factor = if factor.is_finite() && factor > 0.0 { factor } else { 1.0 };
        self
    }
}

impl Element for UniformScale {
    type RequestLayoutState = ();
    type PrepaintState = ();
    fn id(&self) -> Option<ElementId> {
        None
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
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }
    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let transform = self.transform(bounds);
        window.with_subtree_scale(transform, |window| self.child.prepaint(window, cx));
    }
    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let transform = self.transform(bounds);
        window.with_subtree_scale(transform, |window| self.child.paint(window, cx));
    }
}
impl IntoElement for UniformScale {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
