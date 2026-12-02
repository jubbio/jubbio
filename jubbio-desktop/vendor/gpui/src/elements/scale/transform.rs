use crate::{Bounds, Pixels, Point, point};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScaleTransform {
    pub factor: f32,
    pub offset: Point<Pixels>,
}
impl Default for ScaleTransform {
    fn default() -> Self {
        Self {
            factor: 1.0,
            offset: point(Pixels::ZERO, Pixels::ZERO),
        }
    }
}
impl ScaleTransform {
    pub(crate) fn around(centre: Point<Pixels>, factor: f32) -> Self {
        Self {
            factor,
            offset: centre * (1.0 - factor),
        }
    }
    pub(crate) fn compose(self, child: Self) -> Self {
        Self {
            factor: self.factor * child.factor,
            offset: self.offset + child.offset * self.factor,
        }
    }
    pub(crate) fn bounds(self, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        if self == Self::default() {
            return bounds;
        }
        Bounds {
            origin: bounds.origin * self.factor + self.offset,
            size: bounds.size.map(|value| value * self.factor),
        }
    }
}

#[cfg(test)]
mod uniform_scale_tests {
    use super::*;
    use crate::{px, size};
    #[test]
    fn centre_and_layout_origin_are_preserved() {
        let bounds = Bounds::new(point(px(20.0), px(40.0)), size(px(200.0), px(50.0)));
        let scaled = ScaleTransform::around(bounds.center(), 0.98).bounds(bounds);
        assert_eq!(scaled.center(), bounds.center());
        assert!((f32::from(scaled.size.width) - 196.0).abs() < 0.001);
        assert!((f32::from(scaled.size.height) - 49.0).abs() < 0.001);
        assert_eq!(ScaleTransform::default().bounds(bounds), bounds);
    }
    #[test]
    fn nested_parent_and_child_scales_compose_once() {
        let bounds = Bounds::new(point(px(20.0), px(40.0)), size(px(200.0), px(50.0)));
        let parent = ScaleTransform::around(point(px(100.0), px(100.0)), 0.5);
        let child = ScaleTransform::around(bounds.center(), 0.8);
        let nested = parent.compose(child).bounds(bounds);
        let sequential = parent.bounds(child.bounds(bounds));
        assert!((f32::from(nested.origin.x) - f32::from(sequential.origin.x)).abs() < 0.001);
        assert!((f32::from(nested.origin.y) - f32::from(sequential.origin.y)).abs() < 0.001);
        assert_eq!(nested.size, sequential.size);
    }
}
