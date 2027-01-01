//! Private 2026 dashboard story. Requests, statistics and playback state are
//! dropped with the dashboard, on dismissal and on every account change.
use super::*;
use crate::{
    theme::{alpha, inter},
    ui::{icon, SimpleTooltip},
};
use chrono::NaiveDate;
use gpui::{rgb, FocusHandle, FontWeight, MouseButton, Rgba, Window};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

mod art;
mod frame;
mod motion;
mod poster;
mod summary;
mod timeline;
mod view;

/// Tools for other drawings made at run time.
pub(crate) mod drawing {
    pub(crate) use super::poster::{draw, label};
}

use summary::{Scene, Summary, YEAR};
use timeline::Timeline;

pub(crate) struct Year {
    request: Request,
    focus: FocusHandle,
    joined: Option<NaiveDate>,
    main: Option<Value>,
    events: Option<Value>,
    result: Option<Summary>,
    scenes: Vec<Scene>,
    timeline: Timeline,
    seed: u32,
    /// Finished drawings, and whether they already show the account's own picture.
    art: Vec<(Scene, bool, Arc<art::Drawings>)>,
    drawing: Vec<(Scene, bool)>,
    /// The scene on screen and when it appeared; its entrances start there.
    shown: Option<(Scene, Instant)>,
    /// The paper of the scene before it, which fades out.
    paper: Option<u32>,
    opened: Instant,
    /// Renders again when the slide ends. Until then only paint moves.
    wake: Option<gpui::Task<()>>,
    /// Time of this scene that was not paused; it drives the rings, the emblems and the sparkles.
    motion: Duration,
    motion_at: Option<Instant>,
    info: bool,
    animate: bool,
    /// The one moment that a drawing check shows of every scene.
    #[cfg(any(test, debug_assertions))]
    still: Option<f32>,
}

impl Year {
    /// Shared artwork used by the Seyir launcher without any account data.
    pub(crate) fn launcher_contours() -> Arc<gpui::RenderImage> {
        art::banner_art(19, false)
    }

    fn new(request: Request, focus: FocusHandle, joined: Option<NaiveDate>) -> Self {
        let animate = crate::navigation::animations_enabled();
        Self {
            request,
            focus,
            joined,
            main: None,
            events: None,
            result: None,
            scenes: Vec::new(),
            timeline: Timeline::new(animate),
            seed: 0,
            art: Vec::new(),
            drawing: Vec::new(),
            shown: None,
            paper: None,
            opened: Instant::now(),
            wake: None,
            motion: Duration::ZERO,
            motion_at: None,
            info: false,
            animate,
            #[cfg(any(test, debug_assertions))]
            still: None,
        }
    }

    /// The request token belongs to *both* responses. Do not combine a
    /// pre-retry result, or the previous account's data, with a new reply.
    fn receive(&mut self, request: Request, events: bool, value: Value) {
        if self.request != request || self.result.is_some() {
            return;
        }
        if events {
            self.events = Some(value);
        } else {
            self.main = Some(value);
        }
        let (Some(main), Some(events)) = (&self.main, &self.events) else {
            return;
        };
        let data = Summary::read(main, events);
        self.main = None;
        self.events = None;
        if !data.failed() {
            self.scenes = data.scenes(self.joined.is_some());
            let seed =
                (self.request.owner.id as u32).wrapping_mul(2654435761) ^ data.chat.unwrap_or_default().messages as u32;
            self.seed = (seed as i32).unsigned_abs();
        }
        self.result = Some(data);
    }

    fn scene(&self) -> Option<Scene> {
        self.scenes.get(self.timeline.index).copied()
    }

    /// Notes which scene is on screen and brings its ambient time up to date.
    fn animate(&mut self, now: Instant, focused: bool) {
        // Without its drawings a scene would start its entrances with nothing to show.
        let scene = self.scene().filter(|scene| self.drawings(*scene).is_some());
        if self.shown.map(|(shown, _)| shown) != scene {
            if let Some((old, _)) = self.shown {
                self.paper = Some(frame::tones(old).paper);
            }
            self.shown = scene.map(|scene| (scene, now));
            self.motion = Duration::ZERO;
            self.motion_at = None;
        }
        let moving = self.animate && focused && !self.timeline.paused && !self.timeline.held() && scene.is_some();
        if let Some(last) = std::mem::replace(&mut self.motion_at, moving.then_some(now)) {
            self.motion += now.saturating_duration_since(last);
        }
    }

    /// The time of an entrance of the scene, which lasts `length` seconds.
    fn entrance(&self, length: f32) -> gpui::MotionClock {
        #[cfg(any(test, debug_assertions))]
        if let Some(at) = self.still {
            return gpui::MotionClock::stopped(at);
        }
        gpui::MotionClock::once(self.shown.map_or_else(Instant::now, |(_, since)| since), length)
    }

    /// The ambient time, which runs on between two renders. Negative without motion.
    fn ambient(&self) -> gpui::MotionClock {
        #[cfg(any(test, debug_assertions))]
        if let Some(at) = self.still {
            return gpui::MotionClock::stopped(at);
        }
        gpui::MotionClock {
            at: if self.animate { self.motion.as_secs_f32() } else { -1. },
            taken: self.motion_at.unwrap_or_else(Instant::now),
            running: self.motion_at.is_some(),
            length: None,
        }
    }

    fn drawings(&self, scene: Scene) -> Option<Arc<art::Drawings>> {
        // Prefer the one with the picture; the fallback initial stays up until it is ready.
        self.art
            .iter()
            .filter(|(s, _, _)| *s == scene)
            .max_by_key(|(_, pictured, _)| *pictured)
            .map(|(_, _, art)| art.clone())
    }

    fn release(&self, window: &mut Window) {
        for image in self.art.iter().flat_map(|(_, _, art)| art.images()) {
            let _ = window.drop_image(image);
        }
    }

    fn step(&mut self, amount: i32) {
        self.info = false;
        self.timeline.step(amount, self.scenes.len());
    }
}

/// Whether the pointer is over the dashboard banner. The values are the shares of the hovered
/// look that the emblem and the rings had when that last changed.
#[derive(Clone, Copy)]
pub(crate) struct BannerHover {
    on: bool,
    since: Instant,
    from: (f32, f32),
}

impl Default for BannerHover {
    fn default() -> Self {
        Self { on: false, since: Instant::now(), from: (0., 0.) }
    }
}

impl BannerHover {
    fn turn(&mut self, on: bool, now: Instant) {
        if self.on != on {
            let t = now.saturating_duration_since(self.since).as_secs_f32();
            self.from = (motion::stamp(*self, t), motion::contours(*self, t));
            self.on = on;
            self.since = now;
        }
    }
}

impl HomeView {
    #[cfg(any(test, debug_assertions))]
    pub(super) fn bench_year_story(&mut self, scene: &str, cx: &mut Context<Self>) {
        use serde_json::json;
        let Some(owner) = self.account_owner() else { return };
        let Some(board) = self.home_dash.as_mut() else { return };
        if scene == "hover" {
            // A pointer rests on the banner.
            board.year_hover.turn(true, Instant::now());
            return cx.notify();
        }
        let request = Request::new(owner);
        let mut story = Year::new(request, cx.focus_handle(), summary::joined("2026-01-11"));
        let focus = story.focus.clone();
        cx.defer(move |cx| {
            if let Some(window) = cx.windows().first() {
                let _ = window.update(cx, |_, window, _| window.focus(&focus));
            }
        });
        // `peak@0.4` shows that scene 0.4 seconds after it appeared.
        let (scene, still) = scene.split_once('@').unwrap_or((scene, ""));
        story.still = still.parse().ok();
        story.animate |= story.still.is_some();
        if scene != "loading" {
            let months = [125, 402, 653, 521, 400, 730, 812, 608, 405, 617, 993, 734];
            let main = match scene {
                "error" => Value::Null,
                "empty" => json!({"year": YEAR, "messages": 0, "reactions": 0, "activeDays": 0}),
                _ => json!({
                    "year": YEAR, "messages": months.iter().sum::<i32>() - 2217, "reactions": 2217, "activeDays": 241,
                    "calendar": {"firstDay": "2026-01-11", "peakDay": "2026-11-27", "peakCount": 137,
                        "longestStreak": 47, "monthly": months, "replies": 356, "polls": 14,
                        "forwards": 28, "withAttachments": 260},
                    "rewards": {"claimed": 154, "jubit": 1820, "days": 118, "voice": 18},
                }),
            };
            let events = match scene {
                "error" | "partial" => Value::Null,
                "empty" => json!({"year": YEAR, "rsvps": 0}),
                _ => json!({"year": YEAR, "rsvps": 17}),
            };
            story.receive(request, false, main);
            story.receive(request, true, events);
            let target = match scene {
                "first" => Scene::First,
                "messages" => Scene::Messages,
                "reactions" => Scene::Reactions,
                "calendar" => Scene::Calendar,
                "peak" => Scene::Peak,
                "rewards" => Scene::Rewards,
                "events" => Scene::Events,
                "empty" | "partial" | "final" => Scene::Final,
                _ => Scene::Cover,
            };
            story.timeline.index = story.scenes.iter().position(|s| *s == target).unwrap_or_default();
            story.timeline.paused = true;
        }
        board.year = Some(story);
        cx.notify();
    }

    fn current_year_mut(&mut self) -> Option<&mut Year> {
        let owner = self.account_owner()?;
        self.home_dash
            .as_mut()?
            .year
            .as_mut()
            .filter(|s| s.request.owner == owner)
    }

    fn open_year_story(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(owner) = self.account_owner() else { return };
        let joined = self
            .data()
            .and_then(|d| d.me.created_at.as_deref())
            .and_then(summary::joined);
        let Some(board) = self.home_dash.as_mut() else { return };
        let request = Request::new(owner);
        let focus = cx.focus_handle();
        window.focus(&focus);
        let mut story = Year::new(request, focus, joined);
        if let Some(old) = board.year.take() {
            // A retry stays in the open dialog.
            story.opened = old.opened;
            old.release(window);
        }
        board.year = Some(story);
        for (events, endpoint) in [
            (false, "/api/v1/auth/me/year-summary"),
            (true, "/api/v1/guild-event-summary"),
        ] {
            self.run_in_background(
                move |api| {
                    api.silent_json_with_timeout::<Value>(
                        Method::GET,
                        &format!("{endpoint}?year={YEAR}"),
                        None,
                        Some(Duration::from_secs(9)),
                    )
                },
                move |this, result, cx| {
                    if let Some(state) = this.current_year_mut() {
                        state.receive(request, events, result.unwrap_or_default());
                        cx.notify();
                    }
                },
                cx,
            );
        }
        cx.notify();
    }

    fn close_year_story(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(story) = self.home_dash.as_mut().and_then(|board| board.year.take()) {
            story.release(window);
        }
        window.focus(&self.focus_handle);
        cx.notify();
    }

    fn year_key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(story) = self.current_year_mut() else { return };
        let mods = event.keystroke.modifiers;
        if mods.alt || mods.platform || mods.control {
            return;
        }
        let direction = if crate::i18n::rtl() { -1 } else { 1 };
        match event.keystroke.key.as_str() {
            "escape" if story.info => story.info = false,
            "escape" => self.close_year_story(window, cx),
            "right" => story.step(direction),
            "left" => story.step(-direction),
            "space" if !event.is_held && story.scene().is_some_and(|s| s != Scene::Final) => story.timeline.pause(Instant::now()),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}
