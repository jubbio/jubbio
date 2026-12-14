//! The floating voice widget (React `FloatingVoiceWidget.tsx`): a picture-in-picture of the room that follows you while
//! you are in a call but not looking at it. It snaps to six anchor points, can be dragged and resized (aspect locked),
//! shows the best picture of the room (a remote screen, your screen, a remote camera, your camera) or the people, and has
//! a hover layer with the channel name, a dismiss key, the mute key and "Geri Dön".
use super::motion;
use super::VoiceStatus;
use crate::home::HomeView;
use crate::i18n::tr;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, CursorStyle, ElementId, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, SharedString};
use std::time::{Duration, Instant};

const MIN_WIDTH: f32 = 200.0;
const MIN_HEIGHT: f32 = 112.0;
const MAX_WIDTH: f32 = 960.0;
const MAX_HEIGHT: f32 = 540.0;
const DEFAULT_WIDTH: f32 = 280.0;
const DEFAULT_HEIGHT: f32 = 158.0;
const ASPECT: f32 = 16.0 / 9.0;
const SNAP_PADDING: f32 = 16.0;
const EDGE: f32 = 8.0;
/// `transition: left 0.5s cubic-bezier(0.34, 1.56, 0.64, 1)`: the spring with a small overshoot.
const SPRING: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edge {
    N,
    S,
    E,
    W,
    NE,
    NW,
    SE,
    SW,
}

impl Edge {
    fn cursor(self) -> CursorStyle {
        match self {
            Edge::N | Edge::S => CursorStyle::ResizeUpDown,
            Edge::E | Edge::W => CursorStyle::ResizeLeftRight,
            Edge::NE | Edge::SW => CursorStyle::ResizeUpRightDownLeft,
            Edge::NW | Edge::SE => CursorStyle::ResizeUpLeftDownRight,
        }
    }
    fn has(self, side: char) -> bool {
        match (self, side) {
            (Edge::N | Edge::NE | Edge::NW, 'n') => true,
            (Edge::S | Edge::SE | Edge::SW, 's') => true,
            (Edge::E | Edge::NE | Edge::SE, 'e') => true,
            (Edge::W | Edge::NW | Edge::SW, 'w') => true,
            _ => false,
        }
    }
}

/// `getResizeEdge`: which edge or corner of the widget a point (relative to its top-left corner) is on.
pub fn edge_at(x: f32, y: f32, width: f32, height: f32) -> Option<Edge> {
    let (top, bottom, left, right) = (y < EDGE, y > height - EDGE, x < EDGE, x > width - EDGE);
    match (top, bottom, left, right) {
        (true, _, true, _) => Some(Edge::NW),
        (true, _, _, true) => Some(Edge::NE),
        (_, true, true, _) => Some(Edge::SW),
        (_, true, _, true) => Some(Edge::SE),
        (true, ..) => Some(Edge::N),
        (_, true, ..) => Some(Edge::S),
        (_, _, true, _) => Some(Edge::W),
        (_, _, _, true) => Some(Edge::E),
        _ => None,
    }
}

/// `getSnapPoints` + `findNearestSnap`: the anchor closest to the widget's centre.
pub fn nearest_snap(position: (f32, f32), size: (f32, f32), viewport: (f32, f32)) -> (f32, f32) {
    let (vw, vh) = viewport;
    let (w, h) = size;
    let points = [
        (SNAP_PADDING, SNAP_PADDING),
        (vw - w - SNAP_PADDING, SNAP_PADDING),
        (SNAP_PADDING, vh - h - SNAP_PADDING),
        (vw - w - SNAP_PADDING, vh - h - SNAP_PADDING),
        ((vw - w) / 2.0, SNAP_PADDING),
        ((vw - w) / 2.0, vh - h - SNAP_PADDING),
    ];
    let centre = (position.0 + w / 2.0, position.1 + h / 2.0);
    // ties keep the bottom right corner first, like the web's initial `nearest`
    let mut best = points[3];
    let mut best_distance = f32::INFINITY;
    for point in [points[3], points[0], points[1], points[2], points[4], points[5]] {
        let distance = ((centre.0 - (point.0 + w / 2.0)).powi(2) + (centre.1 - (point.1 + h / 2.0)).powi(2)).sqrt();
        if distance < best_distance {
            best_distance = distance;
            best = point;
        }
    }
    best
}

#[derive(Clone, Copy)]
enum Gesture {
    Move,
    Resize(Edge),
}

#[derive(Clone, Copy)]
struct Drag {
    gesture: Gesture,
    start: (f32, f32),
    origin: (f32, f32),
    origin_size: (f32, f32),
}

/// The widget's own state (the web's `useState`s).
pub struct WidgetState {
    /// The channel the widget was dismissed for (`setDismissed(false)` when the channel changes).
    dismissed_for: Option<String>,
    /// Target position; the shown one is eased towards it after a snap.
    position: (f32, f32),
    size: (f32, f32),
    /// Where the spring started and when.
    spring: Option<((f32, f32), Instant)>,
    drag: Option<Drag>,
    cursor: Option<Edge>,
    last_viewport: (f32, f32),
}

impl Default for WidgetState {
    fn default() -> Self {
        Self {
            dismissed_for: None,
            position: (SNAP_PADDING, SNAP_PADDING),
            size: (DEFAULT_WIDTH, DEFAULT_HEIGHT),
            spring: None,
            drag: None,
            cursor: None,
            last_viewport: (0.0, 0.0),
        }
    }
}

impl WidgetState {
    /// The position on screen right now: dragged freely, or eased from where the last snap began.
    fn shown(&self, now: Instant) -> (f32, f32) {
        match (self.drag, self.spring) {
            (Some(_), _) | (None, None) => self.position,
            (None, Some((from, since))) => {
                let t = (now.duration_since(since).as_secs_f32() / SPRING.as_secs_f32()).clamp(0.0, 1.0);
                let eased = motion::cubic_bezier(0.34, 1.56, 0.64, 1.0, t);
                (from.0 + (self.position.0 - from.0) * eased, from.1 + (self.position.1 - from.1) * eased)
            }
        }
    }

    fn animating(&self, now: Instant) -> bool {
        self.drag.is_none() && self.spring.is_some_and(|(_, since)| now.duration_since(since) < SPRING)
    }
}

impl HomeView {
    /// Whether the call's own page is on screen (`isViewingVoiceChannel`).
    pub(super) fn voice_room_on_screen(&self) -> bool {
        let Some(channel) = self.voice.channel_id.as_deref() else { return false };
        if let Some(dm_channel) = self.dm_call_channel() {
            return self.server.is_none()
                && self.dm.as_ref().is_some_and(|state| self.data().and_then(|data| data.dms.get(state.index)).is_some_and(|dm| dm.channel_id == dm_channel))
                || self.voice.panel.fullscreen;
        }
        self.open_voice_scope().is_some_and(|(guild, open, _)| open == channel && self.voice.guild_id.as_deref() == Some(guild.as_str())) || self.voice.panel.fullscreen
    }

    /// `shouldShow`: in a joined call, not looking at it, not dismissed.
    pub(crate) fn voice_widget_visible(&self) -> bool {
        let Some(channel) = self.voice.channel_id.as_deref() else { return false };
        self.voice.status == VoiceStatus::Joined
            && self.voice.widget.dismissed_for.as_deref() != Some(channel)
            && !self.voice_room_on_screen()
    }

    /// The picture the widget shows: a remote screen share, else your own, else a remote camera, else your own.
    fn widget_picture(&self) -> Option<std::sync::Arc<gpui::RenderImage>> {
        let me = self.me_id();
        let pick = |screen: bool, local: bool| {
            self.voice
                .snapshot
                .videos
                .values()
                .find(|video| video.screen == screen && (me.as_deref() == Some(video.identity.as_str())) == local && video.identity != "preview")
                .map(|video| video.image.clone())
        };
        pick(true, false).or_else(|| pick(true, true)).or_else(|| pick(false, false)).or_else(|| pick(false, true))
    }

    /// The layer above the page: the widget, and while it is held, the window-wide catcher of the pointer.
    pub(crate) fn voice_widget_layer(&mut self, window: &gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.voice_widget_visible() {
            self.voice.widget.drag = None;
            return None;
        }
        // the widget shows pictures, so the room's pictures are received while it is on screen
        if !self.voice.media_open {
            self.voice_view_opened(cx);
        }
        let now = Instant::now();
        let viewport = (self.viewport_w, self.viewport_h);
        // a resized window sends the widget to its nearest anchor again
        if self.voice.widget.last_viewport != viewport {
            if self.voice.widget.last_viewport != (0.0, 0.0) {
                self.snap_voice_widget(now);
            } else {
                self.voice.widget.position = nearest_snap(self.voice.widget.position, self.voice.widget.size, viewport);
            }
            self.voice.widget.last_viewport = viewport;
        }
        let state = &self.voice.widget;
        let (x, y) = state.shown(now);
        let (width, height) = state.size;
        let animating = state.animating(now);
        let cursor = state.cursor.map(Edge::cursor).unwrap_or(CursorStyle::OpenHand);
        let dragging = state.drag.is_some();
        if animating {
            window.request_animation_frame();
        }

        let name = self.voice.channel_name.clone().unwrap_or_default();
        let name = if name.is_empty() { tr("voice.voiceChannel").to_owned() } else { name };
        let muted = self.voice.self_mute;
        let content = self.widget_content(cx);
        let group = SharedString::from("voice-widget");

        let top_bar = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(12.0))
            .pt(px(8.0))
            .pb(px(24.0))
            .bg(gpui::linear_gradient(180.0, gpui::linear_color_stop(alpha(tw::black(), 0.5), 0.0), gpui::linear_color_stop(alpha(tw::black(), 0.0), 1.0)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .min_w_0()
                    .child(icon("icons/solar-volume-loud-bold-duotone.svg", 14.0, alpha(tw::white(), 0.7)))
                    .child(
                        div()
                            .max_w(px(120.0))
                            .truncate()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(alpha(tw::white(), 0.8))
                            .child(SharedString::from(name)),
                    ),
            )
            .child(
                div()
                    .id("voice-widget-dismiss")
                    .size(px(24.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.0))
                    .bg(alpha(tw::black(), 0.4))
                    .hover(|style| style.bg(alpha(tw::red_500(), 0.8)))
                    .cursor_pointer()
                    .child(icon("icons/lucide-x.svg", 12.0, alpha(tw::white(), 0.7)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.voice.widget.dismissed_for = this.voice.channel_id.clone();
                        cx.notify();
                    })),
            );
        let bottom_bar = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(12.0))
            .pb(px(8.0))
            .pt(px(24.0))
            .bg(gpui::linear_gradient(0.0, gpui::linear_color_stop(alpha(tw::black(), 0.5), 0.0), gpui::linear_color_stop(alpha(tw::black(), 0.0), 1.0)))
            .child(
                div()
                    .id("voice-widget-mute")
                    .size(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(if muted { alpha(tw::red_500(), 0.8) } else { alpha(tw::black(), 0.4) })
                    .hover(move |style| style.bg(if muted { tw::red_500() } else { alpha(tw::black(), 0.6) }))
                    .child(if muted {
                        icon("icons/jubbio-microphone-off.svg", 14.0, tw::white())
                    } else {
                        icon("icons/jubbio-microphone.svg", 14.0, alpha(tw::white(), 0.8))
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_self_mute(cx);
                    })),
            )
            .child(
                div()
                    .id("voice-widget-back")
                    .px(px(12.0))
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(alpha(Theme::accent_primary(), 0.9))
                    .hover(|style| style.bg(Theme::accent_primary()))
                    .text_size(px(11.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(tw::black())
                    .child(crate::i18n::tr("roles.goBackFull"))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.open_voice_media(cx);
                    })),
            );

        let widget = div()
            .id("voice-widget")
            .group(group.clone())
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(width))
            .h(px(height))
            .cursor(cursor)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.voice.widget.drag.is_some() {
                    return;
                }
                let (x, y) = this.voice.widget.shown(Instant::now());
                let (w, h) = this.voice.widget.size;
                let edge = edge_at(f32::from(event.position.x) - x, f32::from(event.position.y) - y, w, h);
                if edge != this.voice.widget.cursor {
                    this.voice.widget.cursor = edge;
                    cx.notify();
                }
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, event: &MouseDownEvent, _, cx| {
                let now = Instant::now();
                let (x, y) = this.voice.widget.shown(now);
                let (w, h) = this.voice.widget.size;
                let start = (f32::from(event.position.x), f32::from(event.position.y));
                let gesture = match edge_at(start.0 - x, start.1 - y, w, h) {
                    Some(edge) => Gesture::Resize(edge),
                    None => Gesture::Move,
                };
                this.voice.widget.position = (x, y);
                this.voice.widget.spring = None;
                this.voice.widget.drag = Some(Drag { gesture, start, origin: (x, y), origin_size: (w, h) });
                cx.notify();
            }))
            .child(
                div()
                    .relative()
                    .size_full()
                    .rounded(px(16.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(alpha(tw::white(), 0.08))
                    .bg(alpha(Theme::surface_raised(), 0.95))
                    .shadow_2xl()
                    .child(content)
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .flex_col()
                            .justify_between()
                            .opacity(0.0)
                            .group_hover(group, |style| style.opacity(1.0))
                            .child(top_bar)
                            .child(bottom_bar),
                    ),
            );

        let mut layer = div().absolute().inset_0().child(widget);
        if dragging {
            // the pointer is followed over the whole window while the widget is held (`setPointerCapture`)
            layer = layer.child(
                div()
                    .id("voice-widget-catcher")
                    .absolute()
                    .inset_0()
                    .cursor(cursor)
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        this.voice_widget_drag(f32::from(event.position.x), f32::from(event.position.y), cx);
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.voice_widget_release(cx)))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.voice_widget_release(cx))),
            );
        }
        Some(layer.into_any_element())
    }

    /// `handlePointerMove`: a move follows the pointer; a resize keeps the aspect ratio and the opposite corner.
    fn voice_widget_drag(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(drag) = self.voice.widget.drag else { return };
        let (dx, dy) = (x - drag.start.0, y - drag.start.1);
        match drag.gesture {
            Gesture::Move => self.voice.widget.position = (drag.origin.0 + dx, drag.origin.1 + dy),
            Gesture::Resize(edge) => {
                let (origin_w, origin_h) = drag.origin_size;
                let mut new_w = origin_w;
                if edge.has('e') {
                    new_w = origin_w + dx;
                }
                if edge.has('w') {
                    new_w = origin_w - dx;
                }
                // the web derives the width from the vertical drag only for the pure north / south edges
                let mut new_h = if edge.has('s') { origin_h + dy } else if edge.has('n') { origin_h - dy } else { origin_h };
                if matches!(edge, Edge::N | Edge::S) {
                    new_w = new_h * ASPECT;
                }
                new_w = new_w.clamp(MIN_WIDTH, MAX_WIDTH);
                new_h = (new_w / ASPECT).round().clamp(MIN_HEIGHT, MAX_HEIGHT);
                new_w = (new_h * ASPECT).round();
                let mut new_x = drag.origin.0;
                let mut new_y = drag.origin.1;
                if edge.has('w') {
                    new_x = drag.origin.0 + (origin_w - new_w);
                }
                if edge.has('n') {
                    new_y = drag.origin.1 + (origin_h - new_h);
                }
                self.voice.widget.size = (new_w, new_h);
                self.voice.widget.position = (new_x, new_y);
            }
        }
        cx.notify();
    }

    /// `handlePointerUp`: the widget settles on the nearest anchor with the spring.
    fn voice_widget_release(&mut self, cx: &mut Context<Self>) {
        if self.voice.widget.drag.take().is_none() {
            return;
        }
        self.snap_voice_widget(Instant::now());
        cx.notify();
    }

    fn snap_voice_widget(&mut self, now: Instant) {
        let from = self.voice.widget.position;
        let viewport = (self.viewport_w, self.viewport_h);
        let target = nearest_snap(from, self.voice.widget.size, viewport);
        self.voice.widget.position = target;
        self.voice.widget.spring = Some((from, now));
    }

    /// `WidgetContent`: the room's picture, or the people of the room.
    fn widget_content(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(picture) = self.widget_picture() {
            return crate::media::picture(picture, "voice-widget-picture").size_full().object_fit(gpui::ObjectFit::Cover).into_any_element();
        }
        // `VoiceFallback`: up to five of the others with speaking rings, or "connected" when nobody else is there
        let (Some(guild), Some(channel)) = (self.voice.guild_id.clone(), self.voice.channel_id.clone()) else {
            return div().size_full().into_any_element();
        };
        let me = self.me_id();
        let people: Vec<_> = if guild.starts_with("dm-call-") { self.dm_call_people(&channel) } else { self.voice_participants(&guild, &channel) }
            .into_iter()
            .filter(|person| me.as_deref() != Some(person.user_id.as_str()))
            .collect();
        let backdrop = div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .p(px(12.0))
            .bg(gpui::linear_gradient(135.0, gpui::linear_color_stop(Theme::surface_overlay(), 0.0), gpui::linear_color_stop(Theme::surface_raised(), 1.0)));
        if people.is_empty() {
            return backdrop
                .flex_col()
                .gap(px(4.0))
                .child(icon("icons/solar-volume-loud-bold-duotone.svg", 32.0, alpha(tw::white(), 0.3)))
                .child(div().text_size(px(12.0)).text_color(alpha(tw::white(), 0.4)).child(tr("voice.connected")))
                .into_any_element();
        }
        let mut row = div().flex().items_center();
        for (index, person) in people.iter().take(5).enumerate() {
            let speaking = self.voice.snapshot.speaking.contains(&person.user_id) || person.speaking;
            let face = match person.avatar_url.as_deref().filter(|url| !url.is_empty()) {
                Some(url) => self.avatar_shaped(Some(url), &person.name, 36.0, 12.0, Some(18.0), cx),
                None => div()
                    .size(px(36.0))
                    .rounded_full()
                    .bg(Theme::surface_inset())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(alpha(tw::white(), 0.5))
                    .child(SharedString::from(person.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into())))
                    .into_any_element(),
            };
            // `size-10 rounded-full border-2`, the speaking one gets the accent border and `scale-110`
            let side = if speaking { 44.0 } else { 40.0 };
            row = row.child(
                div()
                    .id(ElementId::Name(format!("voice-widget-person-{}", person.user_id).into()))
                    .when(index > 0, |d| d.ml(px(-8.0)))
                    .size(px(side))
                    .flex_none()
                    .rounded_full()
                    .border_2()
                    .border_color(if speaking { Theme::accent_primary() } else { Theme::surface_raised() })
                    .overflow_hidden()
                    .child(face),
            );
        }
        if people.len() > 5 {
            row = row.child(
                div()
                    .ml(px(-8.0))
                    .size(px(40.0))
                    .flex_none()
                    .rounded_full()
                    .border_2()
                    .border_color(Theme::surface_raised())
                    .bg(Theme::surface_inset())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(alpha(tw::white(), 0.5))
                    .child(SharedString::from(format!("+{}", people.len() - 5))),
            );
        }
        backdrop.child(row).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_widget_snaps_to_the_nearest_of_six_anchors() {
        let viewport = (1280.0, 800.0);
        let size = (280.0, 158.0);
        assert_eq!(nearest_snap((20.0, 20.0), size, viewport), (16.0, 16.0));
        assert_eq!(nearest_snap((900.0, 600.0), size, viewport), (1280.0 - 280.0 - 16.0, 800.0 - 158.0 - 16.0));
        assert_eq!(nearest_snap((500.0, 10.0), size, viewport), ((1280.0 - 280.0) / 2.0, 16.0));
    }

    #[test]
    fn edges_and_corners_are_eight_pixels_wide() {
        assert_eq!(edge_at(2.0, 2.0, 280.0, 158.0), Some(Edge::NW));
        assert_eq!(edge_at(279.0, 80.0, 280.0, 158.0), Some(Edge::E));
        assert_eq!(edge_at(100.0, 157.0, 280.0, 158.0), Some(Edge::S));
        assert_eq!(edge_at(100.0, 80.0, 280.0, 158.0), None);
    }
}
