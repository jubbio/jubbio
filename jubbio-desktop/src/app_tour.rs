//! Account-scoped home and server tours using Jubbio UI's spotlight overlay.
use crate::{
    home::{Fetch, HomeView},
    navigation::Route,
    rest::settings_model::UserSettingsPatch,
    theme::{tw, Theme},
};
use gpui::{Context, FocusHandle, IntoElement, Task, Window};
use jubbio_ui::{AppTour, TourAction, TourLabels, TourStep, TourTarget};
use std::{collections::BTreeMap, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Home,
    Friends,
    AddFriend,
    FriendsList,
    Discover,
    DiscoverTabs,
    Servers,
    ServerHeader,
    Channels,
    Messages,
    Members,
}

impl Target {
    fn step(self, anchor: TourTarget) -> TourStep {
        let (key, icon, color) = match self {
            Self::Home => ("home", "icons/solar-home-2-bold-duotone.svg", Theme::accent_primary()),
            Self::Friends => (
                "friends",
                "icons/solar-users-group-rounded-bold-duotone.svg",
                tw::blue_400(),
            ),
            Self::AddFriend => ("addFriend", "icons/lucide-user-plus.svg", tw::emerald_400()),
            Self::FriendsList => (
                "friendsArea",
                "icons/solar-users-group-rounded-bold-duotone.svg",
                tw::blue_400(),
            ),
            Self::Discover => ("discover", "icons/solar-compass-bold-duotone.svg", tw::amber_400()),
            Self::DiscoverTabs => ("discoverTabs", "icons/solar-widget-bold-duotone.svg", tw::amber_400()),
            Self::Servers => ("servers", "icons/solar-server-bold-duotone.svg", tw::blue_400()),
            Self::ServerHeader => (
                "serverHeader",
                "icons/solar-server-minimalistic-bold-duotone.svg",
                tw::blue_400(),
            ),
            Self::Channels => ("channels", "icons/solar-widget-bold-duotone.svg", tw::emerald_400()),
            Self::Messages => (
                "messages",
                "icons/solar-chat-round-dots-bold-duotone.svg",
                tw::amber_400(),
            ),
            Self::Members => (
                "members",
                "icons/solar-users-group-rounded-bold-duotone.svg",
                tw::blue_400(),
            ),
        };
        TourStep::new(
            crate::i18n::tr_dynamic(&format!("tour.steps.{key}.title")),
            crate::i18n::tr_dynamic(&format!("tour.steps.{key}.desc")),
        )
        .target(anchor)
        .icon(icon, color)
    }
}

const HOME: &[Target] = &[
    Target::Home,
    Target::Friends,
    Target::AddFriend,
    Target::FriendsList,
    Target::Discover,
    Target::DiscoverTabs,
    Target::Servers,
];
const SERVER: &[Target] = &[
    Target::ServerHeader,
    Target::Channels,
    Target::Messages,
    Target::Members,
];
const HOME_ID: &str = "home_v1";
const SERVER_ID: &str = "server_v1";

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    Home,
    Server(String),
}

impl Kind {
    fn id(&self) -> &'static str {
        match self {
            Self::Home => HOME_ID,
            Self::Server(_) => SERVER_ID,
        }
    }

    fn steps(&self) -> &'static [Target] {
        match self {
            Self::Home => HOME,
            Self::Server(_) => SERVER,
        }
    }
}

struct ActiveTour {
    kind: Kind,
    steps: Vec<Target>,
    index: usize,
    anchor: TourTarget,
    /// The step whose rail target was already scrolled into view.
    revealed: Option<usize>,
    focus: FocusHandle,
    origin: Route,
    text_channel: Option<String>,
}

#[derive(Default)]
pub(crate) struct TourState {
    pub enabled: bool,
    scheduled: Option<(Kind, Task<()>)>,
    active: Option<ActiveTour>,
    saving: bool,
    pending_save: Option<BTreeMap<String, String>>,
}

impl TourState {
    pub(crate) fn is_active(&self) -> bool {
        self.active.is_some()
    }
}

impl HomeView {
    pub(crate) fn tour_target_is(&self, target: Target) -> bool {
        self.app_tour
            .active
            .as_ref()
            .is_some_and(|tour| tour.steps[tour.index] == target)
    }

    pub(crate) fn tour_probe(&self, target: Target) -> Option<impl IntoElement + use<>> {
        self.app_tour
            .active
            .as_ref()
            .filter(|tour| tour.steps[tour.index] == target)
            .map(|tour| tour.anchor.probe())
    }

    fn tour_completed(&self, id: &str) -> bool {
        self.data()
            .and_then(|data| data.me.settings["completed_tours"][id].as_str())
            .is_some_and(|stamp| !stamp.is_empty())
    }

    fn tour_can_present(&self) -> bool {
        self.app_tour.enabled
            && self.realtime.snapshot_ready
            && self.realtime.error.is_none()
            && !self.moderation_blocks_current_scope()
            && self.moderation.as_ref().is_none_or(|state| !state.dialog_open)
            && !self.updater.gate
            && !self.settings_overlay_open()
            // READY always fills the changelog state; only a visible "what's new" dialog blocks the tour
            && !self.changelog_open()
            && self.member_journey.is_none()
            && self.invite_modal.is_none()
            && !self.oauth_consent_open()
            && self.create_server.is_none()
            && self.quick.is_none()
            && !self.shortcuts_open
            && !self.menu_open
            && self.nav.message_request.is_none()
            && self.nav.pending_guild.is_none()
            && self.nav.pending_dm.is_none()
    }

    fn tour_server(&self) -> Option<Kind> {
        let Route::Guild(guild, _) = self.active_route() else {
            return None;
        };
        let state = self.server.as_ref()?;
        (matches!(state.channels, Fetch::Ready(_))
            && self.open_voice_scope().is_none()
            && self.open_app_scope().is_none()
            && !self.stream_native_visible_scope())
        .then_some(Kind::Server(guild))
    }

    fn auto_tour(&self) -> Option<Kind> {
        if !self.tour_can_present() {
            return None;
        }
        if !self.tour_completed(HOME_ID) {
            return matches!(self.active_route(), Route::Home | Route::Friends).then_some(Kind::Home);
        }
        if self.tour_completed(SERVER_ID) {
            return None;
        }
        self.tour_server()
    }

    pub(crate) fn update_app_tour(&mut self, in_app: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tour) = self.app_tour.active.as_ref() {
            let route = self.active_route();
            let on_route = match &tour.kind {
                Kind::Home => matches!(route, Route::Home | Route::Friends | Route::Discover),
                Kind::Server(id) => matches!(route, Route::Guild(guild, _) if guild == *id),
            };
            if !in_app || !on_route || !self.tour_can_present() {
                let focus = &tour.focus;
                if focus.contains_focused(window, cx) {
                    window.focus(&self.focus_handle);
                }
                self.app_tour.active = None;
                self.invalidate_home_panes(cx);
            } else {
                self.reveal_rail_target(window, cx);
            }
            return;
        }
        let has_input_focus = self.focus_handle.contains_focused(window, cx) && !self.focus_handle.is_focused(window);
        let next = (in_app && !has_input_focus && window.is_window_active())
            .then(|| self.auto_tour())
            .flatten();
        if self.app_tour.scheduled.as_ref().map(|(kind, _)| kind) == next.as_ref() {
            return;
        }
        self.app_tour.scheduled = next.map(|kind| {
            let scheduled = kind.clone();
            let delay = if kind == Kind::Home { 600 } else { 800 };
            let task = cx.spawn_in(window, async move |view, cx| {
                cx.background_executor().timer(Duration::from_millis(delay)).await;
                let _ = view.update_in(cx, |this, window, cx| {
                    this.app_tour.scheduled = None;
                    if window.is_window_active()
                        && (!this.focus_handle.contains_focused(window, cx) || this.focus_handle.is_focused(window))
                        && this.auto_tour().as_ref() == Some(&scheduled)
                    {
                        this.start_tour(scheduled, window, cx);
                    }
                });
            });
            (kind, task)
        });
    }

    /// nextstepjs scrolls the step's element into view. Home, discover and the server list live in the
    /// navigation rail (or the bottom strip), which scrolls when there are many unread DMs or servers:
    /// once per step, ease the rail so the whole target and the spotlight around it are shown.
    fn reveal_rail_target(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let vertical = self.nav_vertical();
        // the floating user panel covers the vertical rail's bottom padding (pb-28 / pb-52 in rail())
        let covered = if !vertical {
            gpui::px(0.0)
        } else if self.voice.status == crate::voice::VoiceStatus::Joined {
            gpui::px(208.0)
        } else {
            gpui::px(112.0)
        };
        let Some(tour) = self.app_tour.active.as_mut() else { return };
        if !matches!(tour.steps[tour.index], Target::Home | Target::Discover | Target::Servers) {
            return;
        }
        tour.anchor.set_inset(gpui::Edges { bottom: covered, ..Default::default() });
        if tour.revealed == Some(tour.index) {
            return;
        }
        // the new step's probe is measured in this frame's layout: come back on the next frame
        // instead of waiting for some other event to render again
        if !tour.anchor.measured() {
            window.request_animation_frame();
            return;
        }
        tour.revealed = Some(tour.index);
        let Some(shift) = tour.anchor.reveal() else { return };
        let rail = &self.rail_scroll;
        let (offset, max) = (rail.offset(), rail.max_offset());
        let target = gpui::point(
            (offset.x + shift.x).clamp(-max.width, gpui::px(0.0)),
            (offset.y + shift.y).clamp(-max.height, gpui::px(0.0)),
        );
        if target != offset {
            // jump: the tour card already glides to the target, an eased scroll would only delay it.
            // The rail is a cached pane: it must render again to show the new offset.
            rail.set_offset(target);
            self.invalidate_home_panes(cx);
            cx.notify();
        }
    }

    pub(crate) fn replay_app_tour(&mut self, server: bool, window: &mut Window, cx: &mut Context<Self>) {
        let kind = if server {
            let Some(kind) = self.tour_server() else { return };
            kind
        } else {
            Kind::Home
        };
        self.shortcuts_open = false;
        if self.tour_can_present() {
            if kind == Kind::Home && !matches!(self.active_route(), Route::Home | Route::Friends) {
                self.open_home_by_user(cx);
            }
            self.start_tour(kind, window, cx);
        }
    }

    pub(crate) fn can_replay_server_tour(&self) -> bool {
        self.tour_server().is_some()
    }

    fn start_tour(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        self.app_tour.scheduled = None;
        let origin = self.active_route();
        let text_channel = match &origin {
            Route::Guild(_, channel) if matches!(kind, Kind::Server(_)) => {
                self.server.as_ref().and_then(|server| match &server.channels {
                    Fetch::Ready(categories) => {
                        let current = channel.as_deref();
                        categories
                            .iter()
                            .flat_map(|category| &category.channels)
                            .filter(|row| matches!(row.channel_type.as_str(), "" | "text" | "announcement"))
                            .min_by_key(|row| Some(row.id.as_str()) != current)
                            .map(|row| row.id.clone())
                    }
                    _ => None,
                })
            }
            _ => None,
        };
        let steps = kind
            .steps()
            .iter()
            .copied()
            .filter(|target| !matches!(target, Target::Messages | Target::Members) || text_channel.is_some())
            .collect();
        let focus = cx.focus_handle();
        window.focus(&focus);
        self.app_tour.active = Some(ActiveTour {
            kind,
            steps,
            index: 0,
            anchor: TourTarget::default(),
            revealed: None,
            focus,
            origin,
            text_channel,
        });
        self.tour_changed(cx);
    }

    fn tour_changed(&self, cx: &mut Context<Self>) {
        self.invalidate_home_panes(cx);
        cx.notify();
    }

    pub(crate) fn app_tour_layer(&self, cx: &mut Context<Self>) -> Option<AppTour> {
        let tour = self.app_tour.active.as_ref()?;
        Some(
            AppTour::new(
                "jubbio-app-tour",
                tour.steps[tour.index].step(tour.anchor.clone()),
                tour.index,
                tour.steps.len(),
                tour.focus.clone(),
            )
            .labels(TourLabels {
                back: crate::i18n::tr("tour.back").into(),
                next: crate::i18n::tr("tour.next").into(),
                skip: crate::i18n::tr("tour.skip").into(),
                finish: crate::i18n::tr("tour.finish").into(),
            })
            .on_action(cx.listener(|this, action, window, cx| this.tour_action(*action, window, cx))),
        )
    }

    fn tour_action(&mut self, action: TourAction, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tour) = self.app_tour.active.as_mut() else {
            return;
        };
        if matches!(action, TourAction::Skip | TourAction::Finish) {
            let tour = self.app_tour.active.take().unwrap();
            window.focus(&self.focus_handle);
            if let Route::Guild(guild, Some(channel)) = &tour.origin {
                if matches!(self.active_route(), Route::Guild(open, Some(current)) if open == *guild && current != *channel)
                {
                    self.open_channel_by_user(channel.clone(), cx);
                }
            }
            self.complete_app_tour(&tour.kind, cx);
            self.tour_changed(cx);
            return;
        }

        tour.index = match action {
            TourAction::Back => tour.index.saturating_sub(1),
            TourAction::Next => (tour.index + 1).min(tour.steps.len() - 1),
            _ => tour.index,
        };
        tour.anchor = TourTarget::default();
        let target = tour.steps[tour.index];
        let origin = tour.origin.clone();
        let text_channel = tour.text_channel.clone();
        let current = self.active_route();
        match target {
            Target::Home | Target::Servers if current != origin => {
                if origin == Route::Home {
                    self.open_home_by_user(cx);
                } else {
                    self.select_by_user(None, cx);
                }
            }
            Target::Friends | Target::AddFriend | Target::FriendsList | Target::Discover
                if current != Route::Friends =>
            {
                self.select_by_user(None, cx);
            }
            Target::DiscoverTabs if current != Route::Discover => self.open_discover_by_user(cx),
            Target::Messages | Target::Members => {
                if let Some(channel) =
                    text_channel.filter(|channel| !matches!(&current, Route::Guild(_, Some(open)) if open == channel))
                {
                    self.open_channel_by_user(channel, cx);
                }
            }
            _ => {}
        }
        self.tour_changed(cx);
    }

    fn complete_app_tour(&mut self, kind: &Kind, cx: &mut Context<Self>) {
        if self.tour_completed(kind.id()) {
            return;
        }
        let Some(data) = self.data_mut() else { return };
        let mut completed: BTreeMap<String, String> =
            serde_json::from_value(data.me.settings["completed_tours"].clone()).unwrap_or_default();
        completed.insert(kind.id().into(), chrono::Utc::now().to_rfc3339());
        if !data.me.settings.is_object() {
            data.me.settings = serde_json::json!({});
        }
        data.me.settings["completed_tours"] = serde_json::json!(&completed);
        self.app_tour.pending_save = Some(completed);
        self.flush_tour_progress(cx);
    }

    fn flush_tour_progress(&mut self, cx: &mut Context<Self>) {
        if self.app_tour.saving {
            return;
        }
        let Some(completed) = self.app_tour.pending_save.take() else {
            return;
        };
        self.app_tour.saving = true;
        self.run_in_background(
            move |api| {
                crate::rest::settings::update_settings(
                    &api,
                    &UserSettingsPatch {
                        completed_tours: Some(completed),
                        ..Default::default()
                    },
                    Some(&crate::rest::settings::SettingsAPIUpdateSettingsOptions { silent: Some(true) }),
                )
                .map(|_| ())
            },
            |this, _, cx| {
                this.app_tour.saving = false;
                this.flush_tour_progress(cx);
            },
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{px, size, Entity, TestAppContext, VisualTestContext};
    use serde_json::json;

    fn fixture<'a>(cx: &'a mut TestAppContext, page: &str) -> (Entity<HomeView>, &'a mut VisualTestContext) {
        cx.update(jubbio_ui::init);
        let (view, visual) = cx.add_window_view(|_, cx| {
            let mut view = HomeView::create(cx, false);
            view.bench_start(page.into(), cx);
            view.bench = None;
            view.app_tour.enabled = true;
            view
        });
        visual.simulate_resize(size(px(1280.0), px(900.0)));
        (view, visual)
    }

    #[gpui::test]
    fn home_tour_routes_between_real_screens_and_persists_skip(cx: &mut TestAppContext) {
        let (view, visual) = fixture(cx, "shell");
        visual.update(|window, cx| {
            view.update(cx, |view, cx| {
                assert_eq!(view.auto_tour(), Some(Kind::Home));
                view.data_mut().unwrap().me.settings = json!({ "completed_tours": { "older": "kept" } });
                view.replay_app_tour(false, window, cx);
            })
        });
        assert!(visual.debug_bounds("app-tour-panel").is_some());
        for _ in 0..5 {
            visual.simulate_keystrokes("right");
        }
        view.update(visual, |view, _| {
            assert_eq!(view.active_route(), Route::Discover);
            assert!(view.tour_target_is(Target::DiscoverTabs));
        });
        visual.simulate_keystrokes("left");
        view.update(visual, |view, _| {
            assert_eq!(view.active_route(), Route::Friends);
            assert!(view.tour_target_is(Target::Discover));
        });
        visual.simulate_keystrokes("escape");
        view.update(visual, |view, _| {
            assert!(!view.app_tour.is_active());
            assert!(view.tour_completed(HOME_ID));
            assert_eq!(view.data().unwrap().me.settings["completed_tours"]["older"], "kept");
            assert_eq!(view.auto_tour(), None);
        });
    }

    #[gpui::test]
    fn server_tour_waits_for_home_and_preserves_the_member_sidebar_preference(cx: &mut TestAppContext) {
        let (view, visual) = fixture(cx, "chat-history");
        visual.update(|window, cx| {
            view.update(cx, |view, cx| {
                assert_eq!(view.auto_tour(), None);
                view.data_mut().unwrap().me.settings = json!({ "completed_tours": { (HOME_ID): "done" } });
                view.server.as_mut().unwrap().show_members = Some(false);
                let kind = view.auto_tour().unwrap();
                assert!(matches!(kind, Kind::Server(_)));
                view.start_tour(kind, window, cx);
            })
        });
        for _ in 0..3 {
            visual.simulate_keystrokes("right");
        }
        view.update(visual, |view, _| {
            assert!(view.tour_target_is(Target::Members));
            assert!(view.server_members_visible());
            assert_eq!(view.server.as_ref().unwrap().show_members, Some(false));
        });
        visual.simulate_keystrokes("right");
        view.update(visual, |view, _| {
            assert!(view.tour_completed(SERVER_ID));
            assert!(!view.server_members_visible());
            assert_eq!(view.auto_tour(), None);
        });
    }
}
