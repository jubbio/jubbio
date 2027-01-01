//! JUBBIO PATCH: CSS-like transforms applied to retained paint. Layout, input geometry and the
//! containing view stay untouched; positions are never rounded to device pixels, so slow drifts are smooth.
//! Pictures and glyphs follow any transform. Rectangles, shadows and paths follow scaling and translation.
use super::paint_animation::PaintEffect;
use crate::scene::{PaintOperation, Primitive};
use crate::{
    AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels,
    TransformationMatrix, Window, point, size,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// A visual state: an opacity and a chain of transforms, applied like a CSS `transform` list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Multiplied with the opacity of the content.
    pub opacity: f32,
    matrix: [[f32; 4]; 4],
}

impl Default for Pose {
    fn default() -> Self {
        let mut matrix = [[0.; 4]; 4];
        for (i, row) in matrix.iter_mut().enumerate() {
            row[i] = 1.;
        }
        Self { opacity: 1., matrix }
    }
}

impl Pose {
    fn then(mut self, next: [[f32; 4]; 4]) -> Self {
        let old = self.matrix;
        self.matrix =
            std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| old[r][k] * next[k][c]).sum()));
        self
    }
    fn edit(self, change: impl FnOnce(&mut [[f32; 4]; 4])) -> Self {
        let mut next = Self::default().matrix;
        change(&mut next);
        self.then(next)
    }
    /// Appends the transforms of another pose, and multiplies its opacity.
    pub fn join(mut self, next: Self) -> Self {
        self.opacity *= next.opacity;
        self.then(next.matrix)
    }
    /// Sets the opacity.
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0., 1.);
        self
    }
    /// `translate(x, y)` in logical pixels.
    pub fn translate(self, x: f32, y: f32) -> Self {
        self.edit(|m| {
            m[0][3] = x;
            m[1][3] = y;
        })
    }
    /// `scale(x, y)`.
    pub fn scale(self, x: f32, y: f32) -> Self {
        self.edit(|m| {
            m[0][0] = x;
            m[1][1] = y;
        })
    }
    /// `rotate()` in degrees.
    pub fn rotate(self, degrees: f32) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        self.edit(|m| {
            m[0][..2].copy_from_slice(&[c, -s]);
            m[1][..2].copy_from_slice(&[s, c]);
        })
    }
    /// `rotateX()` in degrees.
    pub fn rotate_x(self, degrees: f32) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        self.edit(|m| {
            m[1][1..3].copy_from_slice(&[c, -s]);
            m[2][1..3].copy_from_slice(&[s, c]);
        })
    }
    /// `rotateY()` in degrees.
    pub fn rotate_y(self, degrees: f32) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        self.edit(|m| {
            m[0][0] = c;
            m[0][2] = s;
            m[2][0] = -s;
            m[2][2] = c;
        })
    }
    /// `perspective()`, given as one divided by its distance in logical pixels; zero is none.
    pub fn perspective(self, inverse: f32) -> Self {
        self.edit(|m| m[3][2] = -inverse)
    }

    /// The transform of the flat content around `origin`, in device pixels.
    fn flat(&self, origin: [f32; 2], unit: f32) -> Flat {
        let m = &self.matrix;
        let unit = unit.max(0.0001);
        // T(origin) * S(unit) * M * S(1 / unit) * T(-origin)
        let mut h = [
            [m[0][0], m[0][1], m[0][3] * unit],
            [m[1][0], m[1][1], m[1][3] * unit],
            [m[3][0] / unit, m[3][1] / unit, m[3][3]],
        ];
        let last = h[2];
        for (row, o) in h.iter_mut().zip(origin) {
            for (value, w) in row.iter_mut().zip(last) {
                *value += o * w;
            }
        }
        for row in &mut h {
            row[2] -= row[0] * origin[0] + row[1] * origin[1];
        }
        Flat(h)
    }
}

/// A projective map of the plane.
#[derive(Clone, Copy)]
struct Flat([[f32; 3]; 3]);

impl Flat {
    fn map(&self, v: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|r| (0..3).map(|c| self.0[r][c] * v[c]).sum())
    }
    fn perspective(&self) -> bool {
        self.0[2][0].abs() > 1e-7 || self.0[2][1].abs() > 1e-7
    }
    fn upright(&self) -> bool {
        !self.perspective() && self.0[0][1].abs() < 1e-5 && self.0[1][0].abs() < 1e-5
            && self.0[0][0] >= 0. && self.0[1][1] >= 0.
    }
    fn identity(&self) -> bool {
        self.upright() && (self.0[0][0] - 1.).abs() < 1e-6 && (self.0[1][1] - 1.).abs() < 1e-6
            && self.0[0][2].abs() < 1e-3 && self.0[1][2].abs() < 1e-3
    }
    fn rect(&self, b: Bounds<crate::ScaledPixels>) -> Bounds<crate::ScaledPixels> {
        let m = &self.0;
        Bounds {
            origin: point(
                crate::ScaledPixels(m[0][0] * b.origin.x.0 + m[0][2]),
                crate::ScaledPixels(m[1][1] * b.origin.y.0 + m[1][2]),
            ),
            size: size(
                crate::ScaledPixels(m[0][0] * b.size.width.0),
                crate::ScaledPixels(m[1][1] * b.size.height.0),
            ),
        }
    }
    /// The affine map closest to this one around a point.
    fn near(&self, x: f32, y: f32) -> TransformationMatrix {
        let at = |x: f32, y: f32| {
            let p = self.map([x, y, 1.]);
            [p[0] / p[2], p[1] / p[2]]
        };
        let (o, a, b) = (at(x, y), at(x + 0.5, y), at(x, y + 0.5));
        let (ax, ay) = ([(a[0] - o[0]) * 2., (a[1] - o[1]) * 2.], [(b[0] - o[0]) * 2., (b[1] - o[1]) * 2.]);
        TransformationMatrix {
            rotation_scale: [[ax[0], ay[0]], [ax[1], ay[1]]],
            translation: [o[0] - ax[0] * x - ay[0] * y, o[1] - ax[1] * x - ay[1] * y],
        }
    }

    fn apply(&self, primitive: &mut Primitive) {
        let m = &self.0;
        // The smaller scale keeps round corners round.
        let least = m[0][0].min(m[1][1]).max(0.);
        match primitive {
            Primitive::PolychromeSprite(p) => {
                if self.upright() && p.pad & crate::scene::SPRITE_TURNED == 0 {
                    p.bounds = self.rect(p.bounds);
                    p.corner_radii = p.corner_radii.map(|r| *r * least);
                } else {
                    let b = p.bounds;
                    if p.pad & crate::scene::SPRITE_TURNED == 0 {
                        p.pad |= crate::scene::SPRITE_TURNED;
                        p.turn = [b.origin.x.0, b.origin.y.0, 1., b.size.width.0, 0., 0., 0., b.size.height.0, 0.];
                    }
                    for part in p.turn.chunks_exact_mut(3) {
                        part.copy_from_slice(&self.map([part[0], part[1], part[2]]));
                    }
                }
                let axis = usize::from(p.pad & crate::scene::SPRITE_FADE_X == 0);
                if p.pad & (crate::scene::SPRITE_FADE_X | crate::scene::SPRITE_FADE_Y) != 0 {
                    p.fade = p.fade.map(|stop| stop * m[axis][axis] + m[axis][2]);
                }
            }
            Primitive::MonochromeSprite(p) => {
                let c = p.bounds.center();
                let c = p.transformation.apply(point(Pixels(c.x.0), Pixels(c.y.0)));
                p.transformation = self.near(c.x.0, c.y.0).compose(p.transformation);
            }
            Primitive::Shadow(p) => {
                p.bounds = self.rect(p.bounds);
                p.corner_radii = p.corner_radii.map(|r| *r * least);
                p.blur_radius = p.blur_radius * least;
            }
            Primitive::Quad(p) => {
                p.bounds = self.rect(p.bounds);
                p.corner_radii = p.corner_radii.map(|r| *r * least);
            }
            Primitive::Underline(p) => p.bounds = self.rect(p.bounds),
            Primitive::Path(p) => {
                p.bounds = self.rect(p.bounds);
                for vertex in &mut p.vertices {
                    let v = self.map([vertex.xy_position.x.0, vertex.xy_position.y.0, 1.]);
                    vertex.xy_position = point(crate::ScaledPixels(v[0] / v[2]), crate::ScaledPixels(v[1] / v[2]));
                }
            }
            Primitive::Surface(_) => {}
        }
    }
}

/// The time an animation shows. It continues on its own between two renders of the view.
#[derive(Clone, Copy, Debug)]
pub struct MotionClock {
    /// Seconds elapsed at the instant `taken`.
    pub at: f32,
    /// When `at` was measured.
    pub taken: Instant,
    /// A stopped clock keeps showing `at`.
    pub running: bool,
    /// Seconds after which nothing changes any more.
    pub length: Option<f32>,
}

impl MotionClock {
    /// A clock that shows one moment.
    pub fn stopped(at: f32) -> Self {
        Self { at, taken: Instant::now(), running: false, length: None }
    }
    /// A clock started at `since` for an animation that ends.
    pub fn once(since: Instant, length: f32) -> Self {
        Self { at: 0., taken: since, running: true, length: Some(length) }
    }
    fn read(&self, now: Instant) -> f32 {
        if self.running { self.at + now.saturating_duration_since(self.taken).as_secs_f32() } else { self.at }
    }
    fn moving(&self, now: Instant) -> bool {
        // One extra frame shows the final state.
        self.running && self.length.is_none_or(|end| self.read(now) < end + Duration::from_millis(50).as_secs_f32())
    }
}

type Draw = Arc<dyn Fn(f32) -> Pose>;

#[derive(Clone)]
pub(crate) struct Motion {
    clock: MotionClock,
    origin: [f32; 2],
    unit: f32,
    pose: Draw,
    /// The clip around the moving content. Tighter ones belong to the content and move with it.
    clip: Bounds<crate::ScaledPixels>,
}

impl Motion {
    pub(crate) fn moving(&self, now: Instant) -> bool {
        self.clock.moving(now)
    }
    pub(crate) fn apply(&self, primitive: &mut Primitive, now: Instant) {
        let pose = (self.pose)(self.clock.read(now));
        super::paint_animation::fade(primitive, pose.opacity);
        let flat = pose.flat(self.origin, self.unit);
        if !flat.identity() {
            flat.apply(primitive);
            if flat.upright() {
                if let Some(mask) = primitive.clip_mut() {
                    *mask = carry(*mask, flat.rect(*mask), self.clip);
                }
            }
        }
    }
}

/// Moves the edges of a clip that are its own rather than those of the surrounding one.
fn carry(
    old: Bounds<crate::ScaledPixels>,
    moved: Bounds<crate::ScaledPixels>,
    around: Bounds<crate::ScaledPixels>,
) -> Bounds<crate::ScaledPixels> {
    let edge = |old: f32, moved: f32, around: f32| if (old - around).abs() < 0.01 { around } else { moved };
    let (o, m, a) = (old.bottom_right(), moved.bottom_right(), around.bottom_right());
    let from = point(
        crate::ScaledPixels(edge(old.origin.x.0, moved.origin.x.0, around.origin.x.0)),
        crate::ScaledPixels(edge(old.origin.y.0, moved.origin.y.0, around.origin.y.0)),
    );
    let to = point(
        crate::ScaledPixels(edge(o.x.0, m.x.0, a.x.0).max(from.x.0)),
        crate::ScaledPixels(edge(o.y.0, m.y.0, a.y.0).max(from.y.0)),
    );
    Bounds::from_corners(from, to).intersect(&around)
}

/// `mask-image: linear-gradient(transparent, black, black, transparent)` for pictures.
#[derive(Clone, Copy)]
pub(crate) struct Fade {
    horizontal: bool,
    stops: [f32; 4],
}

impl Fade {
    pub(crate) fn apply(&self, primitive: &mut Primitive) {
        if let Primitive::PolychromeSprite(p) = primitive {
            p.pad |= if self.horizontal { crate::scene::SPRITE_FADE_X } else { crate::scene::SPRITE_FADE_Y };
            p.fade = self.stops;
        }
    }
}

enum Change {
    Motion { clock: MotionClock, origin: (f32, f32), pose: Draw, view: Option<(Pixels, f32)> },
    Fade { horizontal: bool, stops: [f32; 4] },
}

/// Moves the paint of `child` along `pose`, a function of the clock's seconds.
pub fn paint_motion(
    child: impl IntoElement,
    clock: MotionClock,
    pose: impl Fn(f32) -> Pose + 'static,
) -> PaintMotion {
    PaintMotion {
        child: child.into_any_element(),
        change: Change::Motion { clock, origin: (0.5, 0.5), pose: Arc::new(pose), view: None },
        reach: None,
    }
}

/// Fades the pictures in `child` in along one axis and out again. The stops are fractions of its box,
/// which does not turn with the transforms inside it.
pub fn paint_fade(child: impl IntoElement, horizontal: bool, stops: [f32; 4]) -> PaintMotion {
    PaintMotion { child: child.into_any_element(), change: Change::Fade { horizontal, stops }, reach: None }
}

/// See [`paint_motion`] and [`paint_fade`].
pub struct PaintMotion {
    child: AnyElement,
    change: Change,
    reach: Option<f32>,
}

impl PaintMotion {
    /// `transform-origin` as fractions of the box; the default is its middle.
    pub fn origin(mut self, x: f32, y: f32) -> Self {
        if let Change::Motion { origin, .. } = &mut self.change {
            *origin = (x, y);
        }
        self
    }
    /// The `perspective` of a parent whose middle is at `x` in the window and level with this box; `inverse`
    /// is one divided by its distance.
    pub fn seen_from(mut self, x: Pixels, inverse: f32) -> Self {
        if let Change::Motion { view, .. } = &mut self.change {
            *view = Some((x, inverse));
        }
        self
    }
    /// Stacks a single picture as if it always covered its box extended by this share of its size, so that
    /// moving over a neighbour cannot change which of the two is on top.
    pub fn reach(mut self, share: f32) -> Self {
        self.reach = Some(share);
        self
    }
}

impl Element for PaintMotion {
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
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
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
        let start = window.next_frame.scene.len();
        match self.reach {
            Some(share) => {
                let by = bounds.size.width.max(bounds.size.height) * share;
                window.paint_layer(bounds.dilate(by), |window| self.child.paint(window, cx));
            }
            None => self.child.paint(window, cx),
        }
        let unit = window.scale_factor() * window.subtree_scale.factor;
        let b = window.subtree_scale.bounds(bounds).scale(window.scale_factor());
        let effect = match &self.change {
            Change::Motion { clock, origin, pose, view } => PaintEffect::Motion(Motion {
                clock: *clock,
                origin: [
                    b.origin.x.0 + b.size.width.0 * origin.0,
                    b.origin.y.0 + b.size.height.0 * origin.1,
                ],
                unit,
                pose: match *view {
                    None => pose.clone(),
                    Some((x, inverse)) => {
                        let pose = pose.clone();
                        let dx = f32::from(x - bounds.origin.x - bounds.size.width * origin.0);
                        let dy = f32::from(bounds.size.height) * (0.5 - origin.1);
                        Arc::new(move |t| {
                            Pose::default().translate(dx, dy).perspective(inverse).translate(-dx, -dy).join(pose(t))
                        })
                    }
                },
                clip: window.content_mask().scale(window.scale_factor()).bounds,
            }),
            Change::Fade { horizontal, stops } => {
                let (from, length) = if *horizontal {
                    (b.origin.x.0, b.size.width.0)
                } else {
                    (b.origin.y.0, b.size.height.0)
                };
                PaintEffect::Fade(Fade { horizontal: *horizontal, stops: stops.map(|stop| from + length * stop) })
            }
        };
        super::paint_animation::attach(window, start, effect);
    }
}

impl IntoElement for PaintMotion {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

pub(crate) fn is_primitive(operation: &PaintOperation) -> Option<&Primitive> {
    match operation {
        PaintOperation::Primitive(Primitive::Surface(_)) => None,
        PaintOperation::Primitive(primitive) => Some(primitive),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(pose: Pose, x: f32, y: f32) -> (f32, f32) {
        let p = pose.flat([100., 50.], 2.).map([x, y, 1.]);
        (p[0] / p[2], p[1] / p[2])
    }
    fn close(a: (f32, f32), b: (f32, f32)) {
        assert!((a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01, "{a:?} != {b:?}");
    }

    #[test]
    fn transforms_compose_like_css_around_the_origin() {
        close(at(Pose::default().rotate(90.), 110., 50.), (100., 60.));
        close(at(Pose::default().translate(3.25, -1.5), 0., 0.), (6.5, -3.));
        // The last transform acts on the content first.
        close(at(Pose::default().translate(10., 0.).rotate(90.), 110., 50.), (120., 60.));
        close(at(Pose::default().rotate_x(60.).scale(2., 1.), 110., 70.), (120., 60.));
        // The side turned away from the viewer gets smaller.
        let turned = Pose::default().perspective(0.01).rotate_y(45.);
        let (right, left) = (at(turned, 120., 50.).0 - 100., 100. - at(turned, 80., 50.).0);
        assert!(right < left && right > 0., "{right} {left}");
        assert!(Pose::default().rotate(0.).flat([9., 9.], 1.5).identity());
    }

    #[test]
    fn clocks_stop_after_their_end_and_while_paused() {
        let start = Instant::now();
        let clock = MotionClock::once(start, 0.5);
        assert!(clock.moving(start + Duration::from_millis(400)));
        assert!(!clock.moving(start + Duration::from_millis(600)));
        let paused = MotionClock { running: false, ..clock };
        assert!(!paused.moving(start));
        assert_eq!(paused.read(start + Duration::from_secs(9)), 0.);
    }
}
