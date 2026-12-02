//! A controlled application tour (web `TourOverlay.tsx` + `tour-overrides.css`, nextstepjs).
//! Render the target probe before the tour layer in the same window.
//!
//! The target shows through a rounded cut-out of the dimmed backdrop and a small arrow between the
//! card and the target points at it; there is no highlight ring.
use crate::{
    h_flex, icon,
    theme::{alpha, inter, Theme},
    v_flex, Button,
};
use gpui::{
    canvas, deferred, div, fill, point, prelude::*, px, quad, size, AnyElement,
    App, AvailableSpace, BorderStyle, Bounds, BoxShadow, Edges, ElementId, FocusHandle, FontWeight, GlobalElementId,
    InspectorElementId, LayoutId, Path, Pixels, Point, Rgba, SharedString, Size, Style, Window,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

const MARGIN: f32 = 16.0;
/// Space between the arrow tip (on the card) and the cut-out.
const ARROW_SPACE: f32 = 6.0;
const ARROW_DEPTH: f32 = 8.0;
const ARROW_HALF: f32 = 9.0;
const GAP: f32 = ARROW_SPACE + ARROW_DEPTH;
/// `.tour-card { width: 340px }`
const PANEL_WIDTH: f32 = 340.0;
const PANEL_RADIUS: f32 = 16.0;
/// Room around the target inside the cut-out, and its corner radius.
const POINTER_PADDING: f32 = 12.0;
const POINTER_RADIUS: f32 = 16.0;
/// `shadowOpacity="0.85"`.
const SHADOW_OPACITY: f32 = 0.85;
/// Step change: the cut-out and the card glide to the new target while the card fades in.
const TRANSITION: Duration = Duration::from_millis(280);

/// A target for this render pass. Add [`Self::probe`] to the target and pass the same handle to the step.
#[derive(Clone, Default)]
pub struct TourTarget(Rc<TargetCells>);

#[derive(Default)]
struct TargetCells {
    /// The part of the target the spotlight shows.
    visible: Cell<Option<Bounds<Pixels>>>,
    /// The target's whole bounds and its usable clip; `None` until the probe has been laid out.
    measured: Cell<Option<(Bounds<Pixels>, Bounds<Pixels>)>>,
    /// Window edges covered by something drawn over the target's scroll container.
    inset: Cell<Edges<Pixels>>,
}

impl TourTarget {
    /// This probe fills its parent. It does not intercept input or affect layout.
    pub fn probe(&self) -> impl IntoElement {
        let cells = self.0.clone();
        canvas(
            move |bounds, window, _| {
                // the inset comes off the window, not off the nearest clip: a target inside a small
                // clipped tile would otherwise lose its whole clip
                let viewport = window.viewport_size();
                let inset = cells.inset.get();
                let usable = Bounds::from_corners(
                    point(inset.left, inset.top),
                    point(viewport.width - inset.right, viewport.height - inset.bottom),
                );
                let clip = window.content_mask().bounds.intersect(&usable);
                let visible = bounds.intersect(&clip);
                cells
                    .visible
                    .set((visible.size.width > px(0.0) && visible.size.height > px(0.0)).then_some(visible));
                cells.measured.set(Some((bounds, clip)));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// Window edges that something drawn over the target's scroll container covers (a floating panel
    /// over the bottom of a rail): the spotlight leaves them out and [`Self::reveal`] keeps the target clear
    /// of them. Set it before the probe is laid out, every frame.
    pub fn set_inset(&self, inset: Edges<Pixels>) {
        self.0.inset.set(inset);
    }

    /// How far the target's scroll container must move its content (as a change of its scroll offset)
    /// to show the whole target with room for the spotlight; `None` when it is already fully shown.
    /// Like nextstepjs' `scrollIntoView`; the host applies it to the container's scroll handle.
    pub fn reveal(&self) -> Option<Point<Pixels>> {
        self.0.measured.get().and_then(|(bounds, clip)| reveal_shift(bounds, clip))
    }

    /// Whether the probe has been laid out since this target was created (so [`Self::reveal`] is
    /// meaningful).
    pub fn measured(&self) -> bool {
        self.0.measured.get().is_some()
    }

    fn visible(&self) -> Option<Bounds<Pixels>> {
        self.0.visible.get()
    }
}

/// See [`TourTarget::reveal`]. Only an axis on which the target itself is cut moves (a target in a
/// narrow rail is not nudged sideways for the spotlight's room); a target larger than the clip is
/// aligned to its start.
fn reveal_shift(target: Bounds<Pixels>, clip: Bounds<Pixels>) -> Option<Point<Pixels>> {
    let room = px(POINTER_PADDING + 4.0);
    let axis = |start: Pixels, end: Pixels, clip_start: Pixels, clip_end: Pixels| {
        if start < clip_start {
            clip_start - (start - room)
        } else if end > clip_end {
            (clip_end - (end + room)).max(clip_start - (start - room))
        } else {
            px(0.0)
        }
    };
    let shift = point(
        axis(target.left(), target.right(), clip.left(), clip.right()),
        axis(target.top(), target.bottom(), clip.top(), clip.bottom()),
    );
    (shift != Point::default()).then_some(shift)
}

pub struct TourStep {
    pub title: SharedString,
    pub description: SharedString,
    pub target: Option<TourTarget>,
    /// The 24px duotone glyph before the title (`step.icon`) and its colour.
    pub icon: Option<(&'static str, Rgba)>,
}

impl TourStep {
    pub fn new(title: impl Into<SharedString>, description: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: description.into(),
            target: None,
            icon: None,
        }
    }

    pub fn target(mut self, target: TourTarget) -> Self {
        self.target = Some(target);
        self
    }

    pub fn icon(mut self, path: &'static str, color: impl Into<Rgba>) -> Self {
        self.icon = Some((path, color.into()));
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TourAction {
    Back,
    Next,
    Skip,
    Finish,
}

/// `back` and `next` are not drawn (the buttons are arrows, as on the web); they stay for callers.
pub struct TourLabels {
    pub back: SharedString,
    pub next: SharedString,
    pub skip: SharedString,
    pub finish: SharedString,
}

impl Default for TourLabels {
    fn default() -> Self {
        Self {
            back: "Back".into(),
            next: "Next".into(),
            skip: "Skip".into(),
            finish: "Got it".into(),
        }
    }
}

type ActionHandler = Rc<dyn Fn(&TourAction, &mut Window, &mut App)>;

/// Renders the current step. The host owns the step index and focuses the supplied handle when opening.
#[derive(IntoElement)]
pub struct AppTour {
    id: ElementId,
    step: TourStep,
    index: usize,
    total: usize,
    focus: FocusHandle,
    labels: TourLabels,
    action: Option<ActionHandler>,
}

impl AppTour {
    /// `index` is zero-based. Supply the same focus handle throughout a tour.
    pub fn new(id: impl Into<ElementId>, step: TourStep, index: usize, total: usize, focus: FocusHandle) -> Self {
        let total = total.max(1);
        Self {
            id: id.into(),
            step,
            index: index.min(total - 1),
            total,
            focus,
            labels: TourLabels::default(),
            action: None,
        }
    }

    pub fn labels(mut self, labels: TourLabels) -> Self {
        self.labels = labels;
        self
    }

    pub fn on_action(mut self, action: impl Fn(&TourAction, &mut Window, &mut App) + 'static) -> Self {
        self.action = Some(Rc::new(action));
        self
    }
}

#[derive(Clone, Copy)]
enum Kind {
    /// `.tour-btn-skip`
    Skip,
    /// `.tour-btn-prev`
    Prev,
    /// `.tour-btn-next`
    Next,
}

fn tour_button(
    id: &'static str,
    kind: Kind,
    content: AnyElement,
    event: TourAction,
    callback: Option<ActionHandler>,
) -> impl IntoElement {
    let base = crate::focus::tabbable(
        Button::frame(id)
            .flex_none()
            .h(px(32.0))
            .rounded(px(10.0))
            .cursor_pointer()
            .whitespace_nowrap()
            .on_click(move |_, window, cx| {
                if let Some(callback) = &callback {
                    callback(&event, window, cx);
                }
            }),
    );
    let white = gpui::rgb(0xffffff);
    match kind {
        Kind::Skip => base
            .px(px(10.0))
            .text_size(px(12.0))
            .font(inter(FontWeight::MEDIUM))
            .text_color(Theme::text_muted())
            .hover(|s| s.text_color(Theme::text_secondary())),
        Kind::Prev => base
            .px(px(14.0))
            .border_1()
            .border_color(alpha(white, 0.07))
            .hover(move |s| s.bg(alpha(white, 0.03)).border_color(alpha(white, 0.1))),
        Kind::Next => base
            .px(px(16.0))
            .bg(Theme::accent_primary())
            .text_size(px(12.5))
            .font(inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_on_accent())
            .hover(|s| s.opacity(0.85)),
    }
    .child(content)
}

impl RenderOnce for AppTour {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let has_back = self.index > 0;
        let last = self.index == self.total - 1;
        let advance = if last { TourAction::Finish } else { TourAction::Next };
        let action = self.action.clone();
        crate::focus::register_trap(&self.focus);
        let viewport = window.viewport_size();
        let width = px(PANEL_WIDTH).min((viewport.width - px(MARGIN * 2.0)).max(px(0.0)));
        let white = gpui::rgb(0xffffff);
        let motion = window
            .use_keyed_state((self.id.clone(), "tour-motion"), cx, |_, _| Rc::new(RefCell::new(Motion::default())))
            .read(cx)
            .clone();
        let progress_t = motion.borrow_mut().step(self.index);
        let fade = motion.borrow().card_opacity(progress_t);

        let body = v_flex()
            .pt(px(20.0))
            .px(px(22.0))
            .gap(px(8.0))
            .child(
                h_flex()
                    .gap(px(10.0))
                    .when_some(self.step.icon, |row, (path, color)| {
                        row.child(icon(path, 24.0, color).flex_none())
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(15.0))
                            .line_height(px(21.0))
                            .font(inter(FontWeight::BOLD))
                            .child(self.step.title),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.0))
                    .line_height(px(21.5))
                    .text_color(Theme::text_secondary())
                    .child(self.step.description),
            );

        let progress = h_flex()
            .text_size(px(12.0))
            .font(inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_muted())
            .child(
                div()
                    .font(inter(FontWeight::BOLD))
                    .text_color(Theme::text_primary())
                    .child((self.index + 1).to_string()),
            )
            .child(format!("\u{a0}/ {}", self.total));

        let next_content = if last {
            div().child(self.labels.finish).into_any_element()
        } else {
            icon("icons/lucide-arrow-right.svg", 16.0, Theme::text_on_accent()).into_any_element()
        };
        let actions = h_flex()
            .ml_auto()
            .gap(px(8.0))
            .child(tour_button(
                "tour-skip",
                Kind::Skip,
                div().child(self.labels.skip).into_any_element(),
                TourAction::Skip,
                self.action.clone(),
            ))
            .when(has_back, |row| {
                row.child(tour_button(
                    "tour-back",
                    Kind::Prev,
                    icon("icons/lucide-arrow-left.svg", 16.0, Theme::text_secondary()).into_any_element(),
                    TourAction::Back,
                    self.action.clone(),
                ))
            })
            .child(tour_button(
                "tour-advance",
                Kind::Next,
                next_content,
                advance,
                self.action.clone(),
            ));

        let footer = h_flex()
            .mt(px(16.0))
            .pt(px(12.0))
            .pb(px(14.0))
            .px(px(22.0))
            .border_t_1()
            .border_color(alpha(white, 0.04))
            .child(progress)
            .child(actions);

        let panel = v_flex()
            .id("app-tour-panel")
            .debug_selector(|| "app-tour-panel".into())
            .occlude()
            .w(width)
            .max_h((viewport.height - px(MARGIN * 2.0)).max(px(0.0)))
            .overflow_y_scroll()
            .rounded(px(PANEL_RADIUS))
            .border_1()
            .border_color(Theme::border_default())
            // Solid (not the web's raised→base gradient) so the attached arrow matches on every side.
            .bg(Theme::surface_raised())
            .shadow(vec![BoxShadow {
                color: gpui::hsla(0.0, 0.0, 0.0, 0.5),
                offset: point(px(0.0), px(24.0)),
                blur_radius: px(80.0),
                spread_radius: px(0.0),
            }])
            .font(inter(FontWeight::NORMAL))
            .text_color(Theme::text_primary())
            .opacity(fade)
            .child(body)
            .child(footer);

        deferred(
            div()
                .id(self.id)
                .absolute()
                .inset_0()
                .occlude()
                .track_focus(&self.focus)
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                .on_key_down(move |key, window, cx| {
                    let event = match key.keystroke.key.as_str() {
                        "escape" => TourAction::Skip,
                        "left" if has_back => TourAction::Back,
                        "right" => advance,
                        _ => return,
                    };
                    if let Some(callback) = &action {
                        callback(&event, window, cx);
                        cx.stop_propagation();
                    }
                })
                .child(TourPanel {
                    target: self.step.target,
                    panel: panel.into_any_element(),
                    width,
                    motion,
                    t: progress_t,
                }),
        )
        .with_priority(240)
    }
}

/// Where the card sits relative to the target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Placement {
    Below,
    Above,
    Right,
    Left,
    Center,
}

struct Layout {
    target: Option<Bounds<Pixels>>,
    panel: Bounds<Pixels>,
    placement: Placement,
    /// Arrow opacity: it appears once the card has (almost) arrived.
    arrow: f32,
}

/// Where the spotlight and the card were drawn, and the running step transition.
#[derive(Default)]
struct Motion {
    index: Option<usize>,
    start: Option<Instant>,
    /// Set when the step changes; the next prepaint takes the last drawn frame as the start.
    capture: bool,
    /// The tour has just opened: fade in place instead of gliding.
    opening: bool,
    from: Option<(Point<Pixels>, Option<Bounds<Pixels>>)>,
    shown: Option<(Point<Pixels>, Option<Bounds<Pixels>>)>,
}

impl Motion {
    /// Linear progress of the running transition (1 when idle); restarts when the step index changes.
    fn step(&mut self, index: usize) -> f32 {
        if self.index != Some(index) {
            self.opening = self.index.is_none();
            self.capture = !self.opening;
            self.index = Some(index);
            self.start = Some(Instant::now());
        }
        self.start
            .map_or(1.0, |start| (start.elapsed().as_secs_f32() / TRANSITION.as_secs_f32()).min(1.0))
    }

    fn card_opacity(&self, t: f32) -> f32 {
        let e = ease_out(t);
        if self.opening { e } else { 0.35 + 0.65 * e }
    }

    fn arrow_opacity(&self, t: f32) -> f32 {
        if self.opening { ease_out(t) } else { ((t - 0.6) / 0.4).clamp(0.0, 1.0) }
    }
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn lerp(a: Pixels, b: Pixels, e: f32) -> Pixels {
    a + (b - a) * e
}

fn lerp_point(a: Point<Pixels>, b: Point<Pixels>, e: f32) -> Point<Pixels> {
    point(lerp(a.x, b.x, e), lerp(a.y, b.y, e))
}

/// Position the measured panel in the same frame that prepaints the target.
struct TourPanel {
    target: Option<TourTarget>,
    panel: AnyElement,
    width: Pixels,
    motion: Rc<RefCell<Motion>>,
    t: f32,
}

impl IntoElement for TourPanel {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for TourPanel {
    type RequestLayoutState = ();
    type PrepaintState = Layout;

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (window.request_layout(Style::default(), [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let viewport = Bounds::new(Point::default(), window.viewport_size());
        let target = self.target.as_ref().and_then(|target| target.visible()).map(|target| {
            let pad = point(px(POINTER_PADDING), px(POINTER_PADDING));
            Bounds::from_corners(target.origin - pad, target.bottom_right() + pad).intersect(&viewport)
        });
        let panel = self.panel.layout_as_root(
            size(AvailableSpace::Definite(self.width), AvailableSpace::MinContent),
            window,
            cx,
        );
        let (origin, placement) = panel_origin(viewport, target, panel);
        let mut motion = self.motion.borrow_mut();
        if motion.capture {
            motion.capture = false;
            motion.from = motion.shown;
        }
        let e = ease_out(self.t);
        let (origin, target) = match motion.from.filter(|_| self.t < 1.0 && !motion.opening) {
            Some((from_origin, from_target)) => (
                lerp_point(from_origin, origin, e),
                match (from_target, target) {
                    (Some(a), Some(b)) => Some(Bounds::from_corners(
                        lerp_point(a.origin, b.origin, e),
                        lerp_point(a.bottom_right(), b.bottom_right(), e),
                    )),
                    (_, target) => target,
                },
            ),
            None => (origin, target),
        };
        motion.shown = Some((origin, target));
        let arrow = motion.arrow_opacity(self.t);
        drop(motion);
        if self.t < 1.0 {
            window.request_animation_frame();
        }
        self.panel.prepaint_at(origin, window, cx);
        Layout {
            target,
            panel: Bounds::new(origin, panel),
            placement,
            arrow,
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        layout: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let viewport = Bounds::new(Point::default(), window.viewport_size());
        let dim = gpui::hsla(0.0, 0.0, 0.0, SHADOW_OPACITY);
        match layout.target {
            Some(target) => {
                // One quad whose huge border is the backdrop: the inner edge of a border is rounded with
                // `radius - width`, so the cut-out gets `POINTER_RADIUS` corners and the outer corners
                // fall far outside the window.
                let spread = viewport.size.width + viewport.size.height;
                let radius = px(POINTER_RADIUS).min(target.size.width.min(target.size.height) / 2.0);
                let outer = Bounds::from_corners(
                    target.origin - point(spread, spread),
                    target.bottom_right() + point(spread, spread),
                );
                window.paint_quad(quad(
                    outer,
                    spread + radius,
                    gpui::transparent_black(),
                    spread,
                    dim,
                    BorderStyle::Solid,
                ));
            }
            None => window.paint_quad(fill(viewport, dim)),
        }
        self.panel.paint(window, cx);
        if let Some(target) = layout.target {
            // Border-coloured triangle 1px larger, then the card-coloured one over it: the card's
            // border runs along the arrow's sides and the fill hides the border under its base.
            if layout.arrow > 0.0 {
                if let Some(outer) = arrow(target, layout.panel, layout.placement, 1.0) {
                    window.paint_path(outer, alpha(Theme::border_default(), layout.arrow));
                }
                if let Some(inner) = arrow(target, layout.panel, layout.placement, 0.0) {
                    window.paint_path(inner, alpha(Theme::surface_raised(), layout.arrow));
                }
            }
        }
    }
}

/// The triangle growing out of the card edge that faces the target, its tip towards the target and
/// its base kept on the edge's straight part. `outline` widens it by that many pixels on its sides.
fn arrow(
    target: Bounds<Pixels>,
    panel: Bounds<Pixels>,
    placement: Placement,
    outline: f32,
) -> Option<Path<Pixels>> {
    let inset = px(PANEL_RADIUS + ARROW_HALF);
    let slope = ARROW_HALF / ARROW_DEPTH;
    // A perpendicular offset of `outline` on both sloped sides moves the tip this far outward.
    let tip_out = outline * (1.0 + slope * slope).sqrt() / slope;
    // The inner fill reaches 1.5px into the card to cover its 1px border; the outline stops at the
    // border's middle.
    let base_in = if outline > 0.0 { 0.5 } else { 1.5 };
    let depth = ARROW_DEPTH + tip_out;
    let half = px(slope * (depth + base_in));
    let (depth, base_in) = (px(depth), px(base_in));
    // `along` is the coordinate on the edge, `edge` its position, `out` the direction to the target.
    let (along, edge, out, horizontal) = match placement {
        Placement::Below => (target.center().x, panel.top(), -1.0, true),
        Placement::Above => (target.center().x, panel.bottom(), 1.0, true),
        Placement::Right => (target.center().y, panel.left(), -1.0, false),
        Placement::Left => (target.center().y, panel.right(), 1.0, false),
        Placement::Center => return None,
    };
    let (low, high) = if horizontal {
        (panel.left() + inset, panel.right() - inset)
    } else {
        (panel.top() + inset, panel.bottom() - inset)
    };
    if low > high {
        return None;
    }
    let along = along.clamp(low, high);
    let at = |a: Pixels, d: Pixels| if horizontal { point(a, edge + d * out) } else { point(edge + d * out, a) };
    let mut path = Path::new(at(along - half, -base_in));
    path.line_to(at(along, depth));
    path.line_to(at(along + half, -base_in));
    Some(path)
}

fn panel_origin(
    viewport: Bounds<Pixels>,
    target: Option<Bounds<Pixels>>,
    panel: Size<Pixels>,
) -> (Point<Pixels>, Placement) {
    let margin = px(MARGIN);
    let gap = px(GAP);
    let left = viewport.left() + margin;
    let top = viewport.top() + margin;
    let right = (viewport.right() - margin - panel.width).max(left);
    let bottom = (viewport.bottom() - margin - panel.height).max(top);
    if let Some(target) = target {
        let x = (target.center().x - panel.width / 2.0).clamp(left, right);
        let y = (target.center().y - panel.height / 2.0).clamp(top, bottom);
        if target.bottom() + gap <= bottom {
            return (point(x, target.bottom() + gap), Placement::Below);
        }
        if target.top() - gap - panel.height >= top {
            return (point(x, target.top() - gap - panel.height), Placement::Above);
        }
        if target.right() + gap <= right {
            return (point(target.right() + gap, y), Placement::Right);
        }
        if target.left() - gap - panel.width >= left {
            return (point(target.left() - gap - panel.width, y), Placement::Left);
        }
    }
    (
        point(
            (viewport.center().x - panel.width / 2.0).clamp(left, right),
            (viewport.center().y - panel.height / 2.0).clamp(top, bottom),
        ),
        Placement::Center,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tour_panel_follows_the_target_without_leaving_the_viewport() {
        let viewport = Bounds::new(Point::default(), size(px(480.0), px(360.0)));
        let panel = size(px(320.0), px(160.0));
        let upper = Bounds::new(point(px(405.0), px(24.0)), size(px(55.0), px(36.0)));
        let below = panel_origin(viewport, Some(upper), panel);
        assert_eq!(below, (point(px(144.0), upper.bottom() + px(GAP)), Placement::Below));

        let lower = Bounds::new(point(px(24.0), px(290.0)), upper.size);
        let above = panel_origin(viewport, Some(lower), panel);
        assert_eq!(
            above,
            (point(px(MARGIN), lower.top() - px(GAP) - panel.height), Placement::Above)
        );
        assert_eq!(
            panel_origin(viewport, None, panel),
            (point(px(80.0), px(100.0)), Placement::Center)
        );
    }

    #[test]
    fn reveal_moves_a_clipped_target_into_view() {
        let clip = Bounds::new(point(px(0.0), px(0.0)), size(px(72.0), px(400.0)));
        let room = POINTER_PADDING + 4.0;
        let shown = Bounds::new(point(px(14.0), px(100.0)), size(px(44.0), px(44.0)));
        assert_eq!(reveal_shift(shown, clip), None);
        let below = Bounds::new(point(px(14.0), px(500.0)), size(px(44.0), px(44.0)));
        assert_eq!(reveal_shift(below, clip), Some(point(px(0.0), px(400.0 - 544.0 - room))));
        let above = Bounds::new(point(px(14.0), px(-60.0)), size(px(44.0), px(44.0)));
        assert_eq!(reveal_shift(above, clip), Some(point(px(0.0), px(60.0 + room))));
    }

    #[test]
    fn arrow_tip_points_at_the_target_from_the_gap() {
        let target = Bounds::new(point(px(100.0), px(40.0)), size(px(60.0), px(30.0)));
        let panel = Bounds::new(point(px(40.0), target.bottom() + px(GAP)), size(px(320.0), px(160.0)));
        assert!(arrow(target, panel, Placement::Below, 0.0).is_some());
        assert!(arrow(target, panel, Placement::Center, 0.0).is_none());
    }
}
