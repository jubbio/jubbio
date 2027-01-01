//! World coordinates deliberately do not depend on a request or object count.
//! Each gesture holds the initial projection and the original objects, so repeated
//! pointer moves cannot accumulate rounding drift during a refresh.
use super::model::{color, Edit, Item, Kind, Point, PALETTE, PAPERS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tool {
    Select,
    Hand,
    Eraser,
    Draw(Kind),
}
impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "tuval.select",
            Tool::Hand => "tuval.hand",
            Tool::Eraser => "tuval.eraser",
            Tool::Draw(k) => k.label(),
        }
    }
    pub fn allowed(self, write: bool) -> bool {
        write || matches!(self, Self::Select | Self::Hand)
    }
}

#[derive(Clone, Debug)]
pub(super) struct Options {
    pub color: u32,
    pub paper: u32,
    pub size: i32,
    pub text_size: i32,
    pub filled: bool,
    pub font: String,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            color: PALETTE[0],
            paper: PAPERS[0],
            size: 5,
            text_size: 22,
            filled: false,
            font: "sans".into(),
        }
    }
}
impl Options {
    pub fn from_item(o: &Item) -> Self {
        let ink = color(&o.color).unwrap_or(PALETTE[0]);
        Self {
            color: ink,
            paper: ink,
            filled: o.filled,
            size: if o.kind == Kind::Marker {
                (o.size + 3) / 4
            } else {
                o.size
            }
            .clamp(1, 24),
            text_size: o.size.clamp(6, 120),
            font: if o.kind.text() { o.font.clone() } else { "sans".into() },
        }
    }
    pub fn apply(&self, item: &mut Item) {
        item.color = format!(
            "#{:06x}",
            if item.kind == Kind::Note {
                self.paper
            } else {
                self.color
            }
        );
        if item.kind.text() {
            item.size = self.text_size;
            item.font = self.font.clone();
        } else {
            item.size = if item.kind == Kind::Marker {
                (self.size * 4).min(96)
            } else {
                self.size
            };
            item.filled = !item.kind.path() && self.filled;
        }
    }
    pub fn text(&self, id: String, kind: Kind, at: Point) -> Item {
        let (w, h) = if kind == Kind::Note { (210, 210) } else { (420, 48) };
        let mut o = Item {
            id,
            kind,
            x: at.x,
            y: at.y,
            w,
            h,
            ..Item::default()
        };
        self.apply(&mut o);
        o
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl From<&Item> for Rect {
    fn from(o: &Item) -> Self {
        Self {
            x: o.x,
            y: o.y,
            w: o.w,
            h: o.h,
        }
    }
}
impl Rect {
    pub fn between(a: Point, b: Point) -> Self {
        Self {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            w: (a.x - b.x).abs().max(1),
            h: (a.y - b.y).abs().max(1),
        }
    }
    pub fn intersects(self, b: Rect) -> bool {
        self.x <= b.x + b.w && self.x + self.w >= b.x && self.y <= b.y + b.h && self.y + self.h >= b.y
    }
    pub fn bounds(items: &[Item]) -> Option<Self> {
        let first = items.first()?;
        let (mut x, mut y, mut r, mut b) = (first.x, first.y, first.x + first.w, first.y + first.h);
        for o in &items[1..] {
            x = x.min(o.x);
            y = y.min(o.y);
            r = r.max(o.x + o.w);
            b = b.max(o.y + o.h);
        }
        Some(Self {
            x,
            y,
            w: r - x,
            h: b - y,
        })
    }
    pub fn resize_hit(self, p: Point, scale: f32) -> bool {
        let radius = (11. / scale).ceil() as i32;
        (self.x + self.w - p.x).abs() <= radius && (self.y + self.h - p.y).abs() <= radius
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Camera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            x: 500.,
            y: 300.,
            zoom: 1.,
        }
    }
}
impl Camera {
    pub fn center(self) -> Point {
        Point::at(self.x.round() as i32, self.y.round() as i32)
    }
    pub fn fit(&mut self, items: &[Item]) {
        if let Some(a) = Rect::bounds(items) {
            self.x = a.x as f32 + a.w as f32 / 2.;
            self.y = a.y as f32 + a.h as f32 / 2.;
            self.zoom = (900. / (a.w + 100) as f32)
                .min(440. / (a.h + 100) as f32)
                .clamp(0.15, 2.);
        } else {
            *self = Self::default();
        }
    }
    pub fn zoom(&mut self, by: f32, anchor: (f32, f32), scale: f32) {
        let next = if by == 0. { 1. } else { (self.zoom * by).clamp(0.15, 6.) };
        let delta = (1. - self.zoom / next) / scale;
        self.x += anchor.0 * delta;
        self.y += anchor.1 * delta;
        self.zoom = next;
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub(super) struct Viewport {
    pub workspace_width: f32,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}
impl Viewport {
    pub fn narrow(self) -> bool {
        self.workspace_width > 0. && self.workspace_width <= 660.
    }
    pub fn padding(self) -> f32 {
        if self.narrow() {
            8.
        } else {
            16.
        }
    }
    pub fn scale(self, camera: Camera) -> f32 {
        ((self.width / 1000.).min(self.height / 600.) * camera.zoom).max(0.001)
    }
    pub fn offset(self, screen: (f32, f32)) -> (f32, f32) {
        (
            screen.0 - self.left - self.width / 2.,
            screen.1 - self.top - self.height / 2.,
        )
    }
    pub fn world(self, camera: Camera, screen: (f32, f32)) -> Point {
        let s = self.scale(camera);
        let (x, y) = self.offset(screen);
        let bounded = |v: f32| (v.round() as i32).clamp(-16000, 16000);
        Point::at(bounded(camera.x + x / s), bounded(camera.y + y / s))
    }
    pub fn place_text(self, camera: Camera, o: &mut Item) {
        let low = self.world(camera, (self.left + 12., self.top + 12.));
        let high = self.world(camera, (self.left + self.width - 12., self.top + self.height - 78.));
        o.x = o.x.min(high.x - o.w).max(low.x);
        o.y = o.y.min(high.y - o.h).max(low.y);
    }
}

pub(super) fn path_points(o: &Item) -> impl Iterator<Item = (f32, f32)> + '_ {
    o.points.iter().map(|p| {
        (
            o.x as f32 + (p.x * o.w) as f32 / 1000.,
            o.y as f32 + (p.y * o.h) as f32 / 1000.,
        )
    })
}

fn hit(o: &Item, p: Point) -> bool {
    if !o.kind.path() {
        return p.x >= o.x && p.x <= o.x + o.w && p.y >= o.y && p.y <= o.y + o.h;
    }
    let (x, y) = (p.x as f32, p.y as f32);
    let threshold = (o.size.max(16) as f32 / 2.).powi(2);
    let mut points = path_points(o);
    let Some((mut ax, mut ay)) = points.next() else {
        return false;
    };
    if (ax - x).powi(2) + (ay - y).powi(2) <= threshold {
        return true;
    }
    for (bx, by) in points {
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(f32::EPSILON)).clamp(0., 1.);
        if (ax + t * dx - x).powi(2) + (ay + t * dy - y).powi(2) <= threshold {
            return true;
        }
        (ax, ay) = (bx, by);
    }
    false
}
pub(super) fn top(items: &[Item], p: Point) -> Option<&Item> {
    items.iter().rev().find(|o| hit(o, p))
}

fn draw(id: &str, kind: Kind, path: &[Point], opts: &Options) -> Item {
    let a = Point::at(
        path.iter().map(|p| p.x).min().unwrap(),
        path.iter().map(|p| p.y).min().unwrap(),
    );
    let b = Point::at(
        path.iter().map(|p| p.x).max().unwrap(),
        path.iter().map(|p| p.y).max().unwrap(),
    );
    let Rect { x, y, w, h } = Rect::between(a, b);
    let mut o = Item {
        id: id.into(),
        kind,
        x,
        y,
        w,
        h,
        ..Item::default()
    };
    opts.apply(&mut o);
    if kind.path() {
        o.points = path
            .iter()
            .map(|p| Point::at(((p.x - x) * 1000 + w / 2) / w, ((p.y - y) * 1000 + h / 2) / h))
            .collect();
    }
    o
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Intent {
    Pan,
    Move,
    Resize,
    Marquee,
    Erase,
    Draw(Kind),
}
pub(super) struct Gesture {
    pub intent: Intent,
    pub before: Vec<Item>,
    pub preview: Edit,
    pub marquee: Option<Rect>,
    pub camera: Camera,
    pub view: Viewport,
    pub start: (f32, f32),
    pub origin: Point,
    path: Vec<Point>,
    id: String,
    options: Options,
}
impl Gesture {
    pub fn new(
        intent: Intent,
        id: String,
        start: (f32, f32),
        camera: Camera,
        view: Viewport,
        options: Options,
        before: Vec<Item>,
    ) -> Self {
        let origin = view.world(camera, start);
        Self {
            intent,
            id,
            start,
            origin,
            camera,
            view,
            options,
            before,
            preview: Edit::default(),
            path: vec![origin],
            marquee: None,
        }
    }
    pub fn update(&mut self, screen: (f32, f32), shift: bool, finish: bool, items: &[Item], camera: &mut Camera) {
        let p = self.view.world(self.camera, screen);
        let (dx, dy) = (p.x - self.origin.x, p.y - self.origin.y);
        match self.intent {
            Intent::Pan => {
                let s = self.view.scale(self.camera);
                camera.x = (self.camera.x - (screen.0 - self.start.0) / s).clamp(-16000., 24000.);
                camera.y = (self.camera.y - (screen.1 - self.start.1) / s).clamp(-16000., 24000.);
            }
            Intent::Marquee => self.marquee = Some(Rect::between(self.origin, p)),
            Intent::Erase => {
                let removed = &mut self.preview.before;
                if let Some(o) = items
                    .iter()
                    .rev()
                    .find(|o| hit(o, p) && !removed.iter().any(|x| x.id == o.id))
                {
                    if !finish || removed.is_empty() || self.path.last() != Some(&p) {
                        removed.push(o.clone());
                    }
                }
                self.path[0] = p;
            }
            Intent::Move | Intent::Resize => {
                let Some(a) = Rect::bounds(&self.before) else { return };
                if dx == 0 && dy == 0 {
                    self.preview = Edit::default();
                    return;
                }
                let (x, y, sx, sy) = if self.intent == Intent::Move {
                    (a.x + dx, a.y + dy, 1., 1.)
                } else if shift || self.before.iter().any(|o| o.kind.text() || o.kind == Kind::Image) {
                    let (w, h) = (a.w as f32, a.h as f32);
                    let ratio = (1. + (dx as f32 * w + dy as f32 * h) / (w * w + h * h)).max(0.05);
                    (a.x, a.y, ratio, ratio)
                } else {
                    (
                        a.x,
                        a.y,
                        (a.w + dx).max(2) as f32 / a.w as f32,
                        (a.h + dy).max(2) as f32 / a.h as f32,
                    )
                };
                let mut after = self.before.clone();
                for o in &mut after {
                    o.x = x + ((o.x - a.x) as f32 * sx).round() as i32;
                    o.y = y + ((o.y - a.y) as f32 * sy).round() as i32;
                    o.w = ((o.w as f32 * sx).round() as i32).max(1);
                    o.h = ((o.h as f32 * sy).round() as i32).max(1);
                    if self.intent == Intent::Resize && o.kind.text() {
                        o.size = ((o.size as f32 * sx.min(sy)).round() as i32).clamp(6, 120);
                    }
                }
                if after.iter().all(Item::valid) {
                    self.preview = Edit {
                        before: self.before.clone(),
                        after,
                    };
                }
            }
            Intent::Draw(kind) => {
                if kind.shape() {
                    let mut end = p;
                    if finish && dx.abs() + dy.abs() < 4 {
                        end = Point::at(self.origin.x + 140, self.origin.y + if kind.path() { 0 } else { 110 });
                    } else if shift {
                        end.y = self.origin.y + dx.abs() * if dy < 0 { -1 } else { 1 };
                    }
                    end.x = end.x.clamp(self.origin.x - 8000, self.origin.x + 8000);
                    end.y = end.y.clamp(self.origin.y - 8000, self.origin.y + 8000);
                    self.path = vec![self.origin, end];
                } else if self.path.last() != Some(&p) {
                    if self.path.len() >= 512 {
                        self.path = self.path.iter().copied().step_by(2).collect();
                    }
                    self.path.push(p);
                }
                let o = draw(&self.id, kind, &self.path, &self.options);
                if o.valid() {
                    self.preview = Edit::adding(vec![o]);
                }
            }
        }
    }
    pub fn select_in(&self, items: &[Item]) -> Vec<String> {
        let mut selected: Vec<_> = self.before.iter().map(|o| o.id.clone()).collect();
        if let Some(area) = self.marquee.filter(|a| a.w > 3 || a.h > 3) {
            for o in items {
                if area.intersects(Rect::from(o)) && !selected.contains(&o.id) {
                    selected.push(o.id.clone());
                }
            }
        }
        selected
    }
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
mod tests;
