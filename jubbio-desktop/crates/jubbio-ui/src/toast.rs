//! The Sonner card (components/ui/sonner.tsx): the rounded 32px toast with a tinted icon tile,
//! title, description, optional action/cancel buttons and a close control.
//!
//! The queue and the bottom-centre stack live in the application (sonner does that in the web);
//! this is the visual card those entries render.

use crate::style::StyledExt;
use crate::theme::{alpha, text, tw, Theme};
use crate::{icon, Button, ButtonSize, ButtonVariant};
use gpui::{
    div, prelude::*, px, App, ClickEvent, Context, ElementId, IntoElement, Render,
    SharedString, Task, Timer, Window,
};
use std::{rc::Rc, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Error,
    Info,
    Warning,
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Toast {
    id: ElementId,
    kind: ToastKind,
    title: SharedString,
    description: Option<SharedString>,
    action: Option<(SharedString, ClickHandler)>,
    cancel: Option<(SharedString, ClickHandler)>,
    content_opacity: f32,
}

impl Toast {
    pub fn new(id: impl Into<ElementId>, kind: ToastKind, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            kind,
            title: title.into(),
            description: None,
            action: None,
            cancel: None,
            content_opacity: 1.0,
        }
    }

    /// A card peeking out behind the front one hides its content.
    pub(crate) fn content_opacity(mut self, opacity: f32) -> Self {
        self.content_opacity = opacity;
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some((label.into(), Rc::new(handler)));
        self
    }

    pub fn cancel(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.cancel = Some((label.into(), Rc::new(handler)));
        self
    }
}

impl RenderOnce for Toast {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let (path, tile, glyph) = match self.kind {
            ToastKind::Success => ("icons/lucide-check.svg", tw::emerald_500(), tw::emerald_400()),
            ToastKind::Error => ("icons/lucide-x.svg", tw::red_500(), tw::red_400()),
            ToastKind::Info => ("icons/lucide-info.svg", tw::blue_500(), tw::blue_400()),
            ToastKind::Warning => (
                "icons/lucide-triangle-alert.svg",
                tw::amber_500(),
                tw::amber_400(),
            ),
        };
        let mut inner = div()
            .w_full()
            .opacity(self.content_opacity)
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(alpha(tile, 0.15))
                    .child(icon(path, 16.0, glyph)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_px(text::SM)
                            .medium()
                            .text_color(Theme::text_primary())
                            .line_height(px(18.0))
                            .child(self.title),
                    )
                    .children(self.description.map(|description| {
                        div()
                            .mt(px(2.0))
                            .text_px(13.0)
                            .text_color(Theme::text_muted())
                            .line_height(px(18.0))
                            .child(description)
                    })),
            );
        let mut actions = div().flex_none().flex().items_center().gap(px(8.0));
        if let Some((label, handler)) = self.cancel {
            actions = actions.child(
                Button::new(
                    ElementId::Name(SharedString::from(format!("{}-cancel", self.id))),
                    label,
                )
                .variant(ButtonVariant::Secondary)
                .size(ButtonSize::Sm)
                .on_click(move |event, window, cx| handler(event, window, cx)),
            );
        }
        if let Some((label, handler)) = self.action {
            actions = actions.child(
                Button::new(
                    ElementId::Name(SharedString::from(format!("{}-action", self.id))),
                    label,
                )
                .size(ButtonSize::Sm)
                .on_click(move |event, window, cx| handler(event, window, cx)),
            );
        }
        inner = inner.child(actions);
        // no close control: a toast leaves on its timer, by a swipe up, or through its own action
        div()
            .relative()
            .w_full()
            .max_w(px(384.0))
            .flex()
            .items_center()
            .pl(px(14.0))
            .pr(px(16.0))
            .py(px(14.0))
            .radius(32.0)
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .shadow(vec![gpui::BoxShadow {
                color: alpha(tw::black(), 0.2).into(),
                offset: gpui::point(px(0.0), px(25.0)),
                blur_radius: px(50.0),
                spread_radius: px(-12.0),
            }])
            .child(inner)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ToastPosition {
    #[default]
    TopCenter,
}

/// A paused timer keeps its remaining lifetime; reopening hover never resets it.
#[derive(Clone, Copy)]
struct Clock {
    remaining: Duration,
    started: Option<Instant>,
}

impl Clock {
    fn pause(&mut self, now: Instant) {
        if let Some(started) = self.started.take() {
            self.remaining = self.remaining.saturating_sub(now.saturating_duration_since(started));
        }
    }

    fn resume(&mut self, now: Instant) -> Duration {
        self.started = Some(now);
        self.remaining
    }
}

struct Entry {
    id: u64,
    kind: ToastKind,
    title: SharedString,
    description: Option<SharedString>,
    leaving: bool,
    leave_at: Instant,
    swipe: f32,
    enter: bool,
    front_at: Instant,
    y: f32,
    y_from: f32,
    inset: f32,
    inset_from: f32,
    motion_at: Instant,
    height: f32,
    was_visible: bool,
    return_y: f32,
    return_at: Instant,
    clock: Clock,
    persistent: bool,
    card: Option<CardContent>,
    timer: Option<Task<()>>,
    timer_epoch: u64,
}

/// `toast.custom(...)`: the bare card the web uses for message and friend-request banners.
#[derive(Clone)]
struct CardContent {
    render: Rc<dyn Fn(&mut App) -> gpui::AnyElement>,
    on_click: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

struct Drag {
    id: u64,
    start_y: f32,
    dy: f32,
}

/// Sonner: the queue and the deck the web keeps in `<Toaster position="top-center" />`. `push` mounts a [`Toast`]
/// card; the newest three are stacked (older ones peek out behind the front card), the deck opens while hovered
/// (which also pauses the timers), a card is swiped away upwards, and timers pause while the window is inactive.
/// Place one `ToastHost` entity in the window root; it renders above the page.
pub struct ToastHost {
    entries: Vec<Entry>,
    next_id: u64,
    hovered: bool,
    active: bool,
    drag: Option<Drag>,
}

impl ToastHost {
    pub fn new() -> Self {
        Self { entries: Vec::new(), next_id: 1, hovered: false, active: true, drag: None }
    }

    /// Kept for source compatibility: the web mounts Sonner at the top centre only.
    pub fn position(self, _position: ToastPosition) -> Self {
        self
    }

    /// Shows a toast for `duration` (`None` or zero: until it is swiped away). Returns its id for [`Self::dismiss`].
    pub fn push(
        &mut self,
        kind: ToastKind,
        title: impl Into<SharedString>,
        description: Option<SharedString>,
        duration: Option<Duration>,
        cx: &mut Context<Self>,
    ) -> u64 {
        let now = Instant::now();
        let id = self.next_id;
        self.next_id += 1;
        let duration = duration.filter(|duration| !duration.is_zero());
        self.entries.push(Entry {
            id,
            kind,
            title: title.into(),
            description: description.filter(|description| !description.is_empty()),
            leaving: false,
            leave_at: now,
            swipe: 0.0,
            enter: true,
            front_at: now,
            y: 0.0,
            y_from: 0.0,
            inset: 0.0,
            inset_from: 0.0,
            motion_at: now,
            height: 62.0,
            was_visible: false,
            return_y: 0.0,
            return_at: now,
            clock: Clock { remaining: duration.unwrap_or_default(), started: None },
            persistent: duration.is_none(),
            card: None,
            timer: None,
            timer_epoch: 0,
        });
        self.sync_timers(cx);
        cx.notify();
        id
    }

    /// `toast.custom`: a bare `bg-surface-raised border-border-subtle rounded-xl px-4 py-3` card holding `render()`
    /// (the message banner), which runs `on_click` and goes away when it is clicked.
    pub fn push_card(
        &mut self,
        render: impl Fn(&mut App) -> gpui::AnyElement + 'static,
        on_click: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
        duration: Option<Duration>,
        cx: &mut Context<Self>,
    ) -> u64 {
        let id = self.push(ToastKind::Info, "", None, duration, cx);
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.card = Some(CardContent { render: Rc::new(render), on_click });
        }
        cx.notify();
        id
    }

    /// The window lost or regained focus: timers stand still while nobody can see the toast.
    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if self.active != active {
            self.active = active;
            if !active {
                self.drag = None;
                self.hovered = false;
            }
            self.sync_timers(cx);
            cx.notify();
        }
    }

    pub fn dismiss(&mut self, id: u64, cx: &mut Context<Self>) {
        self.leave(id, 0.0, cx);
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.entries.clear();
        self.hovered = false;
        self.drag = None;
        cx.notify();
    }

    fn paused(&self) -> bool {
        self.hovered || self.drag.is_some() || !self.active
    }

    fn sync_timers(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let paused = self.paused();
        let mut start = Vec::new();
        for entry in &mut self.entries {
            if entry.leaving || entry.persistent {
                continue;
            }
            if paused {
                if entry.clock.started.is_some() {
                    entry.clock.pause(now);
                    entry.timer_epoch += 1;
                    entry.timer = None;
                }
            } else if entry.clock.started.is_none() {
                let duration = entry.clock.resume(now);
                entry.timer_epoch += 1;
                start.push((entry.id, entry.timer_epoch, duration));
            }
        }
        for (id, epoch, duration) in start {
            let task = cx.spawn(async move |this, cx| {
                Timer::after(duration).await;
                let _ = this.update(cx, |this, cx| {
                    if !this.paused() && this.entries.iter().any(|e| e.id == id && e.timer_epoch == epoch && !e.leaving) {
                        this.leave(id, 0.0, cx);
                    }
                });
            });
            if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id && e.timer_epoch == epoch) {
                entry.timer = Some(task);
            }
        }
    }

    fn hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.hovered != hovered {
            self.hovered = hovered;
            self.sync_timers(cx);
            cx.notify();
        }
    }

    fn start_drag(&mut self, id: u64, y: f32, cx: &mut Context<Self>) {
        if !self.entries.iter().any(|e| e.id == id && !e.leaving) {
            return;
        }
        self.drag = Some(Drag { id, start_y: y, dy: 0.0 });
        if let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) {
            entry.return_y = 0.0;
        }
        self.sync_timers(cx);
        cx.notify();
    }

    fn move_drag(&mut self, y: f32, cx: &mut Context<Self>) {
        if let Some(drag) = &mut self.drag {
            let dy = y - drag.start_y;
            // pulling down resists, pulling up follows the pointer
            drag.dy = if dy <= 0.0 { dy } else { dy / (1.5 + dy / 20.0) };
            cx.notify();
        }
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else { return };
        if drag.dy <= -50.0 {
            self.leave(drag.id, drag.dy, cx);
        } else if let Some(entry) = self.entries.iter_mut().find(|e| e.id == drag.id && !e.leaving) {
            entry.return_y = drag.dy;
            entry.return_at = Instant::now();
        }
        self.sync_timers(cx);
        cx.notify();
    }

    fn leave(&mut self, id: u64, swipe: f32, cx: &mut Context<Self>) {
        let Some(entry) = self.entries.iter_mut().find(|e| e.id == id && !e.leaving) else { return };
        entry.leaving = true;
        entry.leave_at = Instant::now();
        entry.swipe = swipe;
        entry.clock.pause(entry.leave_at);
        entry.timer_epoch += 1;
        entry.timer = None;
        if self.drag.as_ref().is_some_and(|drag| drag.id == id) {
            self.drag = None;
        }
        self.sync_timers(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            Timer::after(Duration::from_millis(320)).await;
            let _ = this.update(cx, |this, cx| {
                this.entries.retain(|e| e.id != id);
                if this.entries.is_empty() {
                    this.hovered = false;
                    this.drag = None;
                }
                this.sync_timers(cx);
                cx.notify();
            });
        })
        .detach();
    }
}

impl Default for ToastHost {
    fn default() -> Self {
        Self::new()
    }
}

impl Render for ToastHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.entries.is_empty() {
            return div().into_any_element();
        }
        let now = Instant::now();
        let animate = window.is_window_active();
        let expanded = self.hovered || self.drag.is_some();
        let visible: Vec<u64> = self.entries.iter().rev().filter(|e| !e.leaving).take(3).map(|e| e.id).collect();
        let front = visible.first().copied();
        let front_height = front
            .and_then(|id| self.entries.iter().find(|e| e.id == id))
            .map(|e| e.height)
            .unwrap_or(62.0);
        let ease = |seconds: f32| 1.0 - (1.0 - (seconds / 0.2).clamp(0.0, 1.0)).powi(5);
        let mut expanded_y = 0.0;
        for (depth, id) in visible.iter().enumerate() {
            let Some(entry) = self.entries.iter_mut().find(|e| e.id == *id) else { continue };
            let y = if expanded { expanded_y } else { depth as f32 * 14.0 };
            let inset = if expanded { 0.0 } else { depth as f32 * 9.0 };
            expanded_y += entry.height + 14.0;
            // Inactive windows don't request animation frames. Paint new toasts at their final
            // position so the first background frame can show the notification.
            if depth > 0 || !animate {
                entry.enter = false;
            }
            if entry.y != y || entry.inset != inset {
                let progress = ease(now.saturating_duration_since(entry.motion_at).as_secs_f32());
                entry.y_from += (entry.y - entry.y_from) * progress;
                entry.inset_from += (entry.inset - entry.inset_from) * progress;
                entry.y = y;
                entry.inset = inset;
                entry.motion_at = now;
            }
            entry.was_visible = true;
        }
        let drag = self.drag.as_ref().map(|d| (d.id, d.dy));

        let mut animated = false;
        let mut stack_height = 0.0_f32;
        let mut cards = Vec::new();
        for entry in &self.entries {
            let shown = visible.contains(&entry.id);
            if !shown && !(animate && entry.leaving && entry.was_visible) {
                continue;
            }
            let id = entry.id;
            let age = now.saturating_duration_since(entry.motion_at).as_secs_f32();
            let progress = if animate { ease(age) } else { 1.0 };
            let mut y = entry.y_from + (entry.y - entry.y_from) * progress;
            let inset = entry.inset_from + (entry.inset - entry.inset_from) * progress;
            let mut opacity = 1.0;
            let entering = entry.enter && now.saturating_duration_since(entry.front_at).as_secs_f32() < 0.32;
            if entering {
                let t = (now.saturating_duration_since(entry.front_at).as_secs_f32() / 0.32).clamp(0.0, 1.0);
                y -= 72.0 * (1.0 - (1.0 - (1.0 - t).powi(5)));
                opacity = t;
            }
            if entry.leaving {
                let t = (now.saturating_duration_since(entry.leave_at).as_secs_f32() / 0.3).clamp(0.0, 1.0);
                y += if entry.swipe != 0.0 { entry.swipe - 360.0 * t } else { -72.0 * t };
                opacity = 1.0 - t;
            } else if let Some((_, dy)) = drag.filter(|(drag_id, _)| *drag_id == id) {
                y += dy;
            } else if animate && entry.return_y != 0.0 {
                y += entry.return_y * (1.0 - ease(now.saturating_duration_since(entry.return_at).as_secs_f32()));
            }
            animated |= animate && (entering
                || age < 0.2
                || entry.leaving
                || (entry.return_y != 0.0 && now.saturating_duration_since(entry.return_at).as_secs_f32() < 0.2));
            if !entry.leaving {
                stack_height = stack_height.max((y + entry.height).max(entry.y + entry.height));
            }
            let back = !expanded && front != Some(id) && !entry.leaving;
            let content: gpui::AnyElement = match &entry.card {
                Some(card) => {
                    let handler = card.on_click.clone();
                    div()
                        .id(("sonner-custom", id))
                        .w(px(320.0))
                        .max_w_full()
                        .px(px(16.0))
                        .py(px(12.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(Theme::border_subtle())
                        .bg(Theme::surface_raised())
                        .shadow_xl()
                        .relative()
                        .opacity(if back { 0.0 } else { 1.0 })
                        .child((card.render)(cx))
                        .when(!entry.leaving, |card| card.child(
                            div().id("notification-open").absolute().inset_0().block_mouse_except_scroll()
                                .rounded(px(12.0)).cursor_pointer()
                                .hover(|style| style.bg(crate::theme::alpha(Theme::surface_overlay(), 0.14)))
                                .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                                    this.start_drag(id, f32::from(event.position.y), cx);
                                    cx.stop_propagation();
                                }))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if let Some(handler) = &handler {
                                        handler(window, cx);
                                    }
                                    this.leave(id, 0.0, cx);
                                })),
                        ))
                        .into_any_element()
                }
                None => {
                    let mut toast = Toast::new(("sonner-toast", id), entry.kind, entry.title.clone())
                        .content_opacity(if back { 0.0 } else { 1.0 });
                    if let Some(description) = entry.description.clone() {
                        toast = toast.description(description);
                    }
                    toast.into_any_element()
                }
            };
            let mut card = div()
                .id(("sonner-card", id))
                .debug_selector(move || format!("sonner-card-{id}").into())
                .absolute()
                .top(px(y))
                .left(px(inset))
                .right(px(inset))
                .opacity(opacity)
                .when(back, |d| d.h(px(front_height)).overflow_hidden())
                .flex()
                .justify_center()
                .child(content);
            if !entry.leaving && entry.card.is_none() {
                card = card.occlude().on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                        this.start_drag(id, f32::from(event.position.y), cx);
                        cx.stop_propagation();
                    }),
                );
            }
            if !back && !entry.leaving {
                let entity = cx.entity();
                card = card.child(
                    gpui::canvas(
                        move |bounds, _, cx| {
                            entity.update(cx, |this, cx| {
                                if let Some(entry) = this.entries.iter_mut().find(|e| e.id == id && !e.leaving) {
                                    let height = f32::from(bounds.size.height) + 2.0;
                                    if height > 0.0 && (entry.height - height).abs() > 0.5 {
                                        entry.height = height;
                                        cx.notify();
                                    }
                                }
                            });
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                );
            }
            cards.push(card);
        }
        let stack = div()
            .id("sonner-stack")
            .relative()
            .w(px(356.0))
            .max_w_full()
            .h(px(stack_height.max(62.0)))
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.hover(*over, cx)))
            .children(cards);
        let weak = cx.weak_entity();
        let move_weak = weak.clone();
        let dragging = drag.is_some();
        let capture = gpui::canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                if animated && window.is_window_active() {
                    window.request_animation_frame();
                }
                if dragging {
                    window.on_mouse_event(move |event: &gpui::MouseMoveEvent, phase, _, cx| {
                        if phase == gpui::DispatchPhase::Capture {
                            let _ = move_weak.update(cx, |this, cx| {
                                if event.dragging() {
                                    this.move_drag(f32::from(event.position.y), cx);
                                } else {
                                    this.end_drag(cx);
                                }
                            });
                            cx.stop_propagation();
                        }
                    });
                    window.on_mouse_event(move |event: &gpui::MouseUpEvent, phase, _, cx| {
                        if phase == gpui::DispatchPhase::Capture && event.button == gpui::MouseButton::Left {
                            let _ = weak.update(cx, |this, cx| {
                                this.move_drag(f32::from(event.position.y), cx);
                                this.end_drag(cx);
                            });
                            cx.stop_propagation();
                        }
                    });
                }
            },
        )
        .absolute()
        .inset_0();
        gpui::deferred(
            div()
                .absolute()
                .top(px(32.0))
                .left_0()
                .w_full()
                .px(px(16.0))
                .flex()
                .justify_center()
                .child(stack)
                .child(capture),
        )
        .with_priority(1000)
        .into_any_element()
    }
}
