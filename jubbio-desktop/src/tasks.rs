//! Tasks page: React layout, shared assets and authenticated APIs.
mod artwork;
pub(crate) mod characters;
mod skeleton;
mod ticket;
use crate::home::{Fetch, HomeView};
use crate::rest::referrals::{DailyJubitTask, ItemDailyTaskId, ReferralPackage, ReferralSummary};
use crate::theme::{alpha, mix, Theme};
use crate::ui::dialog::{dialog_description, dialog_footer, dialog_header, dialog_title, DialogButton};
use crate::ui::{icon, Dialog};
use gpui::{
    div, ease_in_out, img, prelude::*, px, Animation, AnimationExt, AnyElement, Context, ElementId, FontWeight,
    ScrollHandle, SharedString, Window,
};

/// The three tabs, mirroring React's `view` state ("overview" / "tasks" / "rewards").
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Discover,
    Tasks,
    Rewards,
}

impl Tab {
    fn index(self) -> usize {
        match self {
            Tab::Discover => 0,
            Tab::Tasks => 1,
            Tab::Rewards => 2,
        }
    }
}

/// Open state of the tasks page: the loaded summary, the selected tab, the redeem dialog target and
/// its in-flight flag, a status/error notice, and the scroll handle for the thin overlay scrollbar.
pub struct TasksState {
    pub(crate) optional_rewards: crate::account_suggestions::RewardUi,
    pub data: Fetch<ReferralSummary>,
    pub tab: Tab,
    /// The reward the redeem confirmation dialog is open for (React `selected`).
    pub selected: Option<ReferralPackage>,
    pub redeeming: bool,
    /// A task id currently being claimed (spinner on its button).
    pub claiming: Option<ItemDailyTaskId>,
    pub notice: String,
    pub error: String,
    pub scroll: ScrollHandle,
    daily_offset: f32,
    daily_viewport: f32,
    daily_drag: Option<(f32, f32)>,
    daily_dragged: bool,
    instance: u64,
    request: u64,
    attempt: Option<(String, String)>,
    conditions: bool,
    received: Vec<(String, ItemDailyTaskId)>,
    history_jump: std::rc::Rc<std::cell::Cell<bool>>,

}

impl Default for TasksState {
    fn default() -> Self {
        Self {
            data: Fetch::Loading,
            optional_rewards: Default::default(),
            tab: Tab::Discover,
            selected: None,
            redeeming: false,
            claiming: None,
            notice: String::new(),
            error: String::new(),
            scroll: ScrollHandle::new(),
            daily_offset: 0.0,
            daily_viewport: 0.0,
            daily_drag: None,
            daily_dragged: false,
            instance: next_instance(),
            request: 0,
            attempt: None,
            conditions: false,
            received: Vec::new(),
            history_jump: Default::default(),

        }
    }
}

/// Sliding active-tab pill gate, same mechanism as the friends tab strip (`friends/view.rs` `pill`):
/// one highlight box slides (x + width) from the old tab to the new one on a switch, driven by
/// `with_animation`. Render-thread only; a thread-local holds the last active tab, its settled rect,
/// the rect it slides from, and when the switch began.
mod pill {
    use std::cell::RefCell;
    use std::time::{Duration, Instant};

    pub const DURATION: Duration = Duration::from_millis(260);
    pub type Rect = (f32, f32);

    #[derive(Clone)]
    struct State {
        tab: usize,
        curr: Rect,
        prev: Rect,
        since: Instant,
    }

    thread_local! {
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    }

    pub enum Phase {
        Static(Rect),
        Animate { from: Rect, to: Rect },
    }

    pub fn target(tab: usize, curr: Rect) -> Phase {
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            match state.as_ref() {
                None => {
                    *state = Some(State {
                        tab,
                        curr,
                        prev: curr,
                        since: Instant::now(),
                    });
                    Phase::Static(curr)
                }
                Some(s) if s.tab != tab => {
                    let from = s.curr;
                    *state = Some(State {
                        tab,
                        curr,
                        prev: from,
                        since: Instant::now(),
                    });
                    Phase::Animate { from, to: curr }
                }
                Some(s) if s.prev != s.curr && s.since.elapsed() < DURATION => {
                    let from = s.prev;
                    *state = Some(State {
                        tab,
                        curr,
                        prev: from,
                        since: s.since,
                    });
                    Phase::Animate { from, to: curr }
                }
                Some(_) => {
                    *state = Some(State {
                        tab,
                        curr,
                        prev: curr,
                        since: Instant::now(),
                    });
                    Phase::Static(curr)
                }
            }
        })
    }

    pub fn lerp(from: Rect, to: Rect, t: f32) -> Rect {
        (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
    }
}

fn s(text: &str) -> SharedString {
    SharedString::from(text.to_owned())
}

/// `t('referrals.points', { count })` — the "{{count}} Jubit(s)" plural string.
pub(crate) fn points(count: i64) -> String {
    crate::i18n::format("referrals.points", &[("count", &count.to_string())])
}

/// Nexus-pass tier from the reward's duration (React `data-tier`): short ≤3, week ≤7, else month.
fn tier(days: i64) -> usize {
    if days <= 3 {
        0
    } else if days <= 7 {
        1
    } else {
        2
    }
}

/// The three Nexus-pass gradient palettes (Slint `NexusPass`): (top, bottom, edge, ink) per tier.
fn pass_colors(tier: usize) -> (u32, u32, u32, u32) {
    match tier {
        0 => (0x294333, 0x172d23, 0x688d64, 0xc9eda4),
        1 => (0x344961, 0x1d2f43, 0x768ea8, 0xd0e5f8),
        _ => (0x4e3f62, 0x30253e, 0xa490b5, 0xefddfc),
    }
}

/// The soft backdrop colour behind a reward pass (Slint `RewardArt`).
fn reward_art_bg(tier: usize) -> u32 {
    match tier {
        0 => 0xd5dfc9,
        1 => 0xcfd8e6,
        _ => 0xdbd2e3,
    }
}

/// The daily task's solar icon (React `DAILY_TASK_ICONS`), or the check when done.
fn daily_icon(id: &ItemDailyTaskId, done: bool) -> &'static str {
    if done {
        return "icons/solar-check-circle-bold-duotone.svg";
    }
    match id {
        ItemDailyTaskId::DailyLogin => "icons/solar-calendar-date-bold-duotone.svg",
        ItemDailyTaskId::DailyMessages => "icons/solar-chat-round-dots-bold-duotone.svg",
        ItemDailyTaskId::DailyVoice => "icons/solar-headphones-round-bold-duotone.svg",
        ItemDailyTaskId::Other => "icons/solar-stars-bold-duotone.svg",
    }
}

/// The i18n key suffix for a daily task id (React `tasks.daily.<id>.title`).
pub(crate) fn daily_key(id: &ItemDailyTaskId) -> &'static str {
    match id {
        ItemDailyTaskId::DailyLogin => "daily-login",
        ItemDailyTaskId::DailyMessages => "daily-messages",
        ItemDailyTaskId::DailyVoice => "daily-voice",
        ItemDailyTaskId::Other => "daily-login",
    }
}

impl HomeView {
    /// Opens the tasks page and loads the referral summary if not already loaded.
    pub fn open_tasks(&mut self, cx: &mut Context<Self>) {
        self.prepare_route(&crate::navigation::Route::Tasks, cx);
        if self.tasks.is_none() {
            let cached = self.cached_sidebar_tasks();
            let mut state = TasksState::default();
            if let Some(summary) = &cached { state.data = Fetch::Ready(summary.clone()); }
            self.tasks = Some(state);
            self.fetch_optional_rewards(false, cx);
            if cached.is_none() { self.load_tasks(cx); }
            if self.characters.is_none() { self.tasks_load_catalog(cx); }
        }
        self.sync_gateway_subscriptions();
        cx.notify();
    }

    /// Fetches the referral summary (`GET /api/v1/auth/referrals`) on a background thread.
    pub(crate) fn load_tasks(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let Some(state) = self.tasks.as_mut() else { return };
        state.request += 1;
        let request = state.request;
        let instance = state.instance;
        if !matches!(state.data, Fetch::Ready(_)) {
            state.data = Fetch::Loading;
        }
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::referrals::summary(&api)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.tasks.as_mut() else { return };
                if state.instance != instance || state.request != request {
                    return;
                }
                match result {
                    Ok(mut summary) => {
                        if let Some(tasks) = summary.daily_tasks.as_mut() {
                            for task in tasks {
                                if state
                                    .received
                                    .iter()
                                    .any(|(day, id)| day == &task.day && id == &task.id)
                                {
                                    task.claimed = true;
                                    task.claimable = false;
                                }
                            }
                        }
                        state.data = Fetch::Ready(summary.clone());
                        if let Some(settings) = this.settings.as_mut() {
                            settings.referral = Some(Fetch::Ready(summary.clone()));
                            settings.referral_error = None;
                        }
                        this.publish_sidebar_wallet(summary);
                    }
                    Err(error) if matches!(state.data, Fetch::Ready(_)) => state.error = error.message,
                    Err(error) => state.data = Fetch::Failed(error.message),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Claims a daily task (`POST /api/v1/auth/tasks/claim`) and refreshes the summary on success.
    fn claim_task(&mut self, id: ItemDailyTaskId, day: String, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let Some(state) = self.tasks.as_mut() else { return };
        let instance = state.instance;
        if let Fetch::Ready(summary) = &state.data {
            if !summary.daily_tasks.as_ref().is_some_and(|tasks| {
                tasks
                    .iter()
                    .any(|task| task.id == id && task.day == day && task.eligible && task.claimable && !task.claimed)
            }) {
                return;
            }
        } else {
            return;
        }
        {
            if state.claiming.is_some() {
                return;
            }
            state.request += 1;
            state.claiming = Some(id.clone());
            state.error.clear();
        }
        cx.notify();
        let claimed_day = day.clone();
        let claim_id = id.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::referrals::claim_task(&api, &claim_id, &day)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.tasks.as_mut().filter(|state| state.instance == instance) else {
                    return;
                };
                {
                    state.claiming = None;
                    if let Ok(response) = &result {
                        state.received.push((claimed_day.clone(), id.clone()));
                        if let Fetch::Ready(summary) = &mut state.data {
                            if let Some(task) = summary.daily_tasks.as_mut().and_then(|tasks| {
                                tasks.iter_mut().find(|task| task.id == id && task.day == claimed_day)
                            }) {
                                task.claimed = true;
                                task.claimable = false;
                            }
                            if !response.already_claimed {
                                summary.balance += response.amount as i64;
                            }
                        }
                    }
                }
                if let Err(error) = &result {
                    if let Some(state) = this.tasks.as_mut() { state.error = error.message.clone(); }
                }
                if result.is_ok() {
                    this.reward_wallet_changed(cx);
                    this.load_tasks(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the redeem confirmation dialog for a reward.
    fn tasks_select_reward(&mut self, reward: ReferralPackage, cx: &mut Context<Self>) {
        if let Some(state) = self.tasks.as_mut() {
            if state.redeeming {
                return;
            }
            if !matches!(&state.data, Fetch::Ready(summary) if summary.balance >= reward.cost && summary.packages.iter().any(|p| p.id == reward.id && p.cost == reward.cost))
            {
                return;
            }
            if state.attempt.as_ref().is_some_and(|(id, _)| id != &reward.id) {
                state.attempt = None;
            }
            state.selected = Some(reward);
            state.error.clear();
        }
        cx.notify();
    }

    /// Confirms a redemption (`POST /api/v1/auth/referrals/redeem`) and refreshes on success.
    fn tasks_redeem_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let (reward, balance) = {
            let Some(state) = self.tasks.as_ref() else { return };
            let Some(reward) = state.selected.clone() else { return };
            if state.redeeming {
                return;
            }
            let balance = match &state.data {
                Fetch::Ready(summary) => summary.balance,
                _ => 0,
            };
            (reward, balance)
        };
        if balance < reward.cost {
            return;
        }
        let Some(state) = self.tasks.as_mut() else { return };
        let instance = state.instance;
        let key = state
            .attempt
            .get_or_insert_with(|| (reward.id.clone(), gen_idempotency_key()))
            .1
            .clone();
        {
            state.request += 1;
            state.redeeming = true;
            state.error.clear();
            state.notice.clear();
        }
        cx.notify();
        let cost = reward.cost;
        let package_id = reward.id.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            let response = crate::rest::referrals::redeem(&api, &package_id, &key, cost)?;
            let _ = crate::rest::subscriptions::get_subscription_status(&api);
            let me = api.current_user().ok();
            Ok::<_, crate::app_api::ApiError>((response, me))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.tasks.as_mut().filter(|state| state.instance == instance) else {
                    return;
                };
                {
                    state.redeeming = false;
                    match &result {
                        Ok((response, _)) => {
                            state.selected = None;
                            state.attempt = None;
                            if let Fetch::Ready(summary) = &mut state.data {
                                summary.balance = (summary.balance - response.cost).max(0);
                            }
                            state.notice = crate::i18n::format(
                                "referrals.redeemed",
                                &[("days", &response.duration_days.to_string())],
                            );
                        }
                        Err(error) => state.error = error.message.clone(),
                    }
                }
                if let Ok((_, Some(me))) = &result {
                    if let Some(data) = this.data_mut().filter(|data| data.me.id == me.id) {
                        data.me = me.clone();
                    }
                }
                if result.is_ok() {
                    this.reward_wallet_changed(cx);
                    this.load_tasks(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn tasks_dismiss_redeem(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.tasks.as_mut() {
            if !state.redeeming {
                state.selected = None;
                cx.notify();
            }
        }
    }

    fn tasks_set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if let Some(state) = self.tasks.as_mut() {
            state.tab = tab;
            cx.notify();
        }
    }

    // ---- rendering ----

    /// The whole tasks page content region (fills the space right of the home sidebar).
    pub fn tasks_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (loading, failed, summary) = match self.tasks.as_ref().map(|state| &state.data) {
            Some(Fetch::Loading) => (true, None, None),
            Some(Fetch::Failed(error)) => (false, Some(error.clone()), None),
            Some(Fetch::Ready(summary)) => (false, None, Some(summary.clone())),
            None => (true, None, None),
        };
        let tab = self.tasks.as_ref().map(|state| state.tab).unwrap_or(Tab::Discover);
        let notice = self
            .tasks
            .as_ref()
            .map(|state| state.notice.clone())
            .unwrap_or_default();
        let error = self.tasks.as_ref().map(|state| state.error.clone()).unwrap_or_default();

        let hero = self.tasks_hero(cx);
        let tabs = self.tasks_tabs(summary.as_ref(), window, cx);

        let body: AnyElement = if loading {
            self.tasks_skeleton(tab, cx)
        } else if let Some(message) = failed {
            div()
                .w_full()
                .px(px(32.0))
                .py(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(Theme::destructive())
                        .child(s(&message)),
                )
                .child(
                    div()
                        .id("tasks-retry")
                        .w(px(100.0))
                        .h(px(36.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .cursor_pointer()
                        .bg(alpha(Theme::surface_inset(), 0.6))
                        .hover(|style| style.bg(Theme::interactive_muted()))
                        .text_size(px(12.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(s(crate::i18n::tr("referrals.retry")))
                        .on_click(cx.listener(|this, _, _, cx| this.load_tasks(cx))),
                )
                .into_any_element()
        } else if let Some(summary) = summary {
            self.tasks_body(tab, &summary, &notice, &error, cx)
        } else {
            div().into_any_element()
        };

        let scroll = self
            .tasks
            .as_ref()
            .map(|state| state.scroll.clone())
            .unwrap_or_default();
        let column = div()
            .id("tasks-scroll")
            .debug_selector(|| "tasks-scroll".into())
            .relative()
            .w(px(self.tasks_width()))
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .flex()
            .flex_col()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(px(if self.tasks_width() <= 520.0 {
                        615.0
                    } else if self.tasks_width() <= 760.0 {
                        655.0
                    } else {
                        535.0
                    }))
                    .bg(gpui::linear_gradient(
                        180.0,
                        gpui::linear_color_stop(gpui::rgb(0x182b28), 0.0),
                        gpui::linear_color_stop(Theme::surface_base(), 1.0),
                    )),
            )
            .child(hero)
            .children(tabs)
            .child(body)
            .child(div().h(px(40.0)).flex_none());

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .bg(Theme::surface_base())
            .child(column)
            .child(crate::ui::scrollbar::div_scrollbar("tasks-scrollbar", &scroll))
            .into_any_element()
    }

    /// Keep the hero in normal flow: the title and the two actions determine
    /// its height even inside the scroll view or with longer localized labels.
    fn tasks_hero(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let width = self.tasks_width();
        let narrow = width < 680.;
        let rtl = crate::i18n::rtl();
        let pad = if width < 520. { 16. } else if narrow { 22. } else { 36. };
        let coin_size = if width < 470. {
            0.
        } else if narrow {
            (width * 0.16).min(96.)
        } else {
            (width * 0.22).clamp(144., 230.)
        };
        let gap = if coin_size > 0. { 20. } else { 0. };
        let copy_width = (width - 2. * pad - coin_size - gap).clamp(1., 660.);
        let title_size = if narrow {
            (copy_width * 0.073).clamp(23., 39.)
        } else {
            (self.viewport_w * 0.032).clamp(30., 44.)
        };
        let eyebrow = div()
            .w(px(copy_width))
            .flex()
            .when(rtl, |d| d.flex_row_reverse())
            .items_center()
            .gap(px(6.))
            .child(icon("icons/solar-stars-bold-duotone.svg", 14., gpui::rgb(0xc2e2cb)).flex_none())
            .child(
                div().min_w_0().text_size(px(12.)).line_height(px(18.))
                    .text_color(gpui::rgb(0xc2e2cb))
                    .whitespace_normal()
                    .child(s(crate::i18n::tr("tasks.heroEyebrow"))),
            );
        let headline = |id: &'static str, key: &'static str, color| {
            div()
                .debug_selector(move || id.into())
                .w(px(copy_width))
                .text_size(px(title_size))
                .line_height(px((title_size * 1.08).ceil()))
                .font(crate::theme::inter(FontWeight::BOLD))
                .text_color(gpui::rgb(color))
                .whitespace_normal()
                .child(s(crate::i18n::tr(key)))
        };
        let title = div()
            .flex().flex_col()
            .child(headline("tasks-title", "tasks.heroTitle", 0xf5f8f2))
            .child(headline("tasks-title-accent", "tasks.heroTitleAccent", 0xc6ef9a));
        let description = div()
            .debug_selector(|| "tasks-intro".into())
            .w(px(copy_width.min(350.)))
            .text_size(px(13.))
            .line_height(px(20.))
            .text_color(gpui::rgb(0xb4c5bd))
            .whitespace_normal()
            .child(s(crate::i18n::tr("tasks.heroDescription")));
        let primary = div()
            .id("tasks-hero-tasks")
            .debug_selector(|| "tasks-hero-tasks".into())
            .flex_none()
            .whitespace_nowrap()
            .h(px(38.0))
            .px(px(if narrow { 14.0 } else { 20.0 }))
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded(px(9.0))
            .cursor_pointer()
            .bg(gpui::rgb(0xc1ed86))
            .hover(|style| style.bg(gpui::rgb(0xd2f5a8)))
            .child(
                div()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(gpui::rgb(0x20310f))
                    .child(s(crate::i18n::tr("tasks.exploreTasks"))),
            )
            .child(icon(
                "icons/lucide-arrow-up-right.svg",
                14.0,
                gpui::rgb(0x20310f),
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.tasks_set_tab(Tab::Tasks, cx);
                if let Some(state) = &this.tasks {
                    state.scroll.scroll_to_top_of_item(2);
                }
            }));
        let secondary = div()
            .id("tasks-hero-rewards")
            .debug_selector(|| "tasks-hero-rewards".into())
            .flex_none()
            .whitespace_nowrap()
            .h(px(38.0))
            .px(px(if narrow { 14.0 } else { 20.0 }))
            .flex()
            .items_center()
            .rounded(px(9.0))
            .cursor_pointer()
            .border_1()
            .border_color(gpui::rgba(0xc3dec52a))
            .bg(gpui::rgba(0xffffff05))
            .hover(|style| style.bg(gpui::rgba(0xffffff0e)))
            .child(
                div()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(gpui::rgb(0xe0e9e1))
                    .child(s(crate::i18n::tr("tasks.exploreRewards"))),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.tasks_set_tab(Tab::Rewards, cx);
                if let Some(state) = &this.tasks {
                    state.scroll.scroll_to_top_of_item(2);
                }
            }));


        let copy = div()
            .w(px(copy_width))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(if narrow { 9. } else { 12. }))
            .when(rtl, |d| d.items_end().text_right())
            .child(eyebrow)
            .child(title)
            .child(description)
            .child(
                div()
                    .mt(px(4.))
                    .w(px(copy_width))
                    .flex()
                    .flex_wrap()
                    .when(rtl, |d| d.flex_row_reverse())
                    .items_center()
                    .gap(px(10.))
                    .child(primary)
                    .child(secondary),
            );
        div()
            .debug_selector(|| "tasks-hero".into())
            .w(px(width))
            .flex_none()
            .px(px(pad))
            .py(px(if narrow { 20. } else { 28. }))
            .when(!narrow, |d| d.min_h(px(348.)))
            .flex()
            .when(rtl, |d| d.flex_row_reverse())
            .items_center()
            .justify_between()
            .gap(px(gap))
            .child(copy)
            .when(coin_size > 0., |d| d.child(
                div()
                    .debug_selector(|| "tasks-hero-coin".into())
                    .w(px((width - 2. * pad - copy_width - gap).max(coin_size)))
                    .h(px(coin_size))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(crate::ui::JubitIcon::new().size(coin_size)),
            ))
            .into_any_element()
    }

    /// The three-tab strip with the sliding pill, the Jubit-history button and the balance chip
    /// (React `.navigationRow`). Returns `None` while the summary is loading (balance unknown).
    fn tasks_tabs(
        &mut self,
        summary: Option<&ReferralSummary>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let selected = self.tasks.as_ref().map(|state| state.tab)?;
        let compact = self.tasks_width() <= 520.0;
        let pending = self
            .tasks
            .as_ref()
            .is_some_and(|state| matches!(state.data, Fetch::Loading));

        // Tab labels + counts (React: Tasks shows 1 + unclaimed dailies, Rewards shows packages+1).
        let task_count = summary
            .map(|summary| {
                1 + summary
                    .daily_tasks
                    .as_ref()
                    .map(|tasks| tasks.iter().filter(|task| !task.claimed).count() as i64)
                    .unwrap_or(0)
            })
            .unwrap_or(0);
        let reward_count = summary.map(|summary| summary.packages.len() as i64 + 1).unwrap_or(0);
        let tabs: [(Tab, &'static str, i64); 3] = [
            (Tab::Discover, crate::i18n::tr("tasks.discover"), 0),
            (Tab::Tasks, crate::i18n::tr("nav.tasks"), task_count),
            (Tab::Rewards, crate::i18n::tr("tasks.rewards"), reward_count),
        ];

        // Geometry for the sliding pill, measured from shaped label + count widths (same approach
        // as the friends strip). These constants must match the button styling below.
        const STRIP_PAD_X: f32 = 0.0;
        let btn_gap: f32 = if compact { 16.0 } else { 23.0 };
        const BTN_PAD_X: f32 = 0.0;
        const LABEL_COUNT_GAP: f32 = 7.0;
        const LABEL_SIZE: f32 = 13.0;
        const COUNT_SIZE: f32 = 10.0;

        let measure = |text: &str, size: f32| -> f32 {
            if text.is_empty() {
                return 0.0;
            }
            let text: SharedString = SharedString::from(text.to_owned());
            let run = gpui::TextRun {
                len: text.len(),
                font: crate::theme::inter(FontWeight::MEDIUM),
                color: Theme::text_primary().into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let shaped = window.text_system().shape_line(text, px(size), &[run], None);
            f32::from(shaped.width)
        };

        let mut x = STRIP_PAD_X;
        let mut active_rect: Option<pill::Rect> = None;
        let mut geom: Vec<(f32, f32)> = Vec::with_capacity(3);
        for (tab, label, count) in &tabs {
            let label_w = measure(label, LABEL_SIZE);
            let count_w = if !compact && (*count > 0 || (pending && *tab != Tab::Discover)) {
                LABEL_COUNT_GAP + (measure(&count.to_string(), COUNT_SIZE) + 8.0).max(19.0)
            } else {
                0.0
            };
            let width = BTN_PAD_X + label_w + count_w + BTN_PAD_X;
            geom.push((x, width));
            if *tab == selected {
                active_rect = Some((x, width));
            }
            x += width + btn_gap;
        }

        let pill: Option<AnyElement> = active_rect.map(|rect| {
            let base = div()
                .absolute()
                .bottom(px(-1.0))
                .h(px(2.0))
                .rounded(px(2.0))
                .bg(Theme::accent_primary());
            match pill::target(selected.index(), rect) {
                pill::Phase::Static((px_x, w)) => base.left(px(px_x)).w(px(w)).into_any_element(),
                pill::Phase::Animate { from, to } => base
                    .with_animation(
                        ElementId::Name(format!("tasks-pill-{}", selected.index()).into()),
                        Animation::new(pill::DURATION).with_easing(ease_in_out),
                        move |el, delta| {
                            let (px_x, w) = pill::lerp(from, to, delta);
                            el.left(px(px_x)).w(px(w))
                        },
                    )
                    .into_any_element(),
            }
        });

        let buttons: Vec<AnyElement> = tabs
            .iter()
            .map(|(tab, label, count)| {
                let active = *tab == selected;
                let tab = *tab;
                let count = *count;
                div()
                    .id(("tasks-tab", tab.index() as u64))
                    .debug_selector(move || format!("tasks-tab-{}", tab.index()))
                    .relative()
                    .h(px(62.0))
                    .px(px(BTN_PAD_X))
                    .flex()
                    .items_center()
                    .gap(px(LABEL_COUNT_GAP))
                    .rounded(px(6.0))
                    .cursor_pointer()
                    .hover(|style| style.text_color(Theme::text_primary()))
                    .on_click(cx.listener(move |this, _, _, cx| this.tasks_set_tab(tab, cx)))
                    .child(
                        div()
                            .text_size(px(LABEL_SIZE))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(if active {
                                Theme::text_primary()
                            } else {
                                Theme::text_tertiary()
                            })
                            .child(s(label)),
                    )
                    .when(!compact && (count > 0 || (pending && tab != Tab::Discover)), |b| {
                        b.child(
                            div()
                                .min_w(px(19.0))
                                .h(px(18.0))
                                .px(px(4.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(5.0))
                                .bg(Theme::surface_overlay())
                                .text_size(px(COUNT_SIZE))
                                .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(if pending {
                                    String::new()
                                } else {
                                    count.to_string()
                                })),
                        )
                    })
                    .into_any_element()
            })
            .collect();

        let tab_strip = div()
            .relative()
            .h(px(62.0))
            .flex()
            .items_center()
            .gap(px(btn_gap))
            .children(pill)
            .children(buttons);

        // Right side: Jubit-history link + balance chip.
        let balance = summary.map(|summary| summary.balance);
        let history_button = div()
            .id("tasks-history")
            .debug_selector(|| "tasks-history-button".into())
            .h(px(36.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .group("tasks-history")
            .child(crate::title_bar::hover_icon(
                "icons/solar-history-bold-duotone.svg",
                16.0,
                Theme::text_tertiary(),
                Theme::text_primary(),
                "tasks-history",
            ))
            .when(!compact, |d| {
                d.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(Theme::text_tertiary())
                        .group_hover("tasks-history", |style| style.text_color(Theme::text_primary()))
                        .child(s(crate::i18n::tr("tasks.pointsHistory"))),
                )
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.tasks_set_tab(Tab::Discover, cx);
                if let Some(state) = &this.tasks {
                    state.history_jump.set(true);
                }
            }));
        let balance_chip = div()
            .h(px(44.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .gap(px(9.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .child(crate::ui::JubitIcon::new().size(24.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::SEMIBOLD)))
                    .text_color(Theme::text_primary())
                    .when(pending, |d| d.child(skeleton::bar(1.0, 14.0).w(px(72.0))))
                    .when(!pending, |d| {
                        d.child(s(&balance.map(points).unwrap_or_else(|| "—".to_owned())))
                    }),
            );

        Some(
            div()
                .debug_selector(|| "tasks-header".into())
                .w(px(self.tasks_content_width()))
                .flex_none()
                .mx(px(self.tasks_padding()))
                .min_h(px(62.0))
                .flex_wrap()
                .flex()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(Theme::border_subtle())
                .child(tab_strip)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(history_button)
                        .child(balance_chip),
                )
                .into_any_element(),
        )
    }

    /// The per-tab body below the strip.
    fn tasks_body(
        &mut self,
        tab: Tab,
        summary: &ReferralSummary,
        notice: &str,
        error: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut column = div()
            .debug_selector(|| "tasks-content".into())
            .w(px(self.tasks_width()))
            .min_w_0()
            .flex_none()
            .flex()
            .flex_col()
            .px(px(self.tasks_padding()))
            .pt(px(26.0))
            .gap(px(28.0));

        if !notice.is_empty() {
            column = column.child(
                div()
                    .w_full()
                    .px(px(14.0))
                    .py(px(12.0))
                    .rounded(px(9.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(Theme::surface_raised())
                    .text_size(px(12.0))
                    .text_color(Theme::text_secondary())
                    .child(s(notice)),
            );
        }
        if !error.is_empty() {
            column = column.child(
                div()
                    .text_size(px(13.0))
                    .text_color(Theme::destructive())
                    .child(s(error)),
            );
        }

        match tab {
            Tab::Discover => {
                column = column
                    .children(self.tasks_daily(summary, cx))
                    .children(self.optional_reward_panel(false, cx))
                    .child(self.tasks_section_heading(
                        crate::i18n::tr("tasks.forYou"),
                        "",
                        Some(crate::i18n::tr("tasks.allTasks")),
                        cx,
                    ))
                    .child(self.tasks_discovery_grid(summary, cx))
                    .child(self.tasks_rewards(summary, cx))
                    .child(self.tasks_character_rewards(cx))
                    .child(self.tasks_history(summary));
            }
            Tab::Tasks => {
                column = column
                    .children(self.tasks_daily(summary, cx))
                    .children(self.optional_reward_panel(false, cx))
                    .child(self.tasks_section_heading(
                        crate::i18n::tr("tasks.earnPoints"),
                        crate::i18n::tr("tasks.tasksDescription"),
                        None,
                        cx,
                    ))
                    .child(self.tasks_discovery_grid(summary, cx));
            }
            Tab::Rewards => {
                column = column
                    .child(self.tasks_rewards(summary, cx))
                    .child(self.tasks_character_rewards(cx))
                    .child(self.tasks_history(summary));
            }
        }
        column.into_any_element()
    }

    fn tasks_section_heading(
        &self,
        title: &str,
        description: &str,
        link: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let heading_width = (self.tasks_content_width() - if link.is_some() { 140. } else { 0. }).max(1.);
        let mut left = div().w(px(heading_width)).min_w_0().flex().flex_col().gap(px(4.0)).child(
            div()
                .w(px(heading_width))
                .whitespace_normal()
                .text_size(px(16.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_primary())
                .child(s(title)),
        );
        if !description.is_empty() {
            left = left.child(
                div()
                    .w(px(heading_width))
                    .whitespace_normal()
                    .line_height(px(18.))
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(s(description)),
            );
        }
        let link_el = link.map(|label| {
            div()
                .id("tasks-all-link")
                .flex()
                .items_center()
                .gap(px(5.0))
                .cursor_pointer()
                .group("tasks-all-link")
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(Theme::text_tertiary())
                        .group_hover("tasks-all-link", |style| style.text_color(Theme::text_primary()))
                        .child(s(label)),
                )
                .child(icon(
                    "icons/lucide-arrow-up-right.svg",
                    14.0,
                    Theme::text_tertiary(),
                ))
                .on_click(cx.listener(|this, _, _, cx| this.tasks_set_tab(Tab::Tasks, cx)))
        });
        div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .child(left)
            .children(link_el)
            .into_any_element()
    }

    /// The daily-tasks rail (React `DailyTasks`): heading + reset time, then the fixed-width cards.
    /// Returns `None` when there are no daily tasks.
    fn tasks_daily(&mut self, summary: &ReferralSummary, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tasks = summary.daily_tasks.as_ref().filter(|tasks| !tasks.is_empty())?;
        let reset = tasks
            .first()
            .map(|task| format_clock(&task.resets_at))
            .filter(|time| !time.is_empty())
            .unwrap_or_default();
        let claiming = self.tasks.as_ref().and_then(|state| state.claiming.clone());

        let heading = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_size(px(16.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(s(crate::i18n::tr("tasks.dailyTitle"))),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(s(&crate::i18n::format("tasks.dailyReset", &[("time", &reset)]))),
            );

        // Claimed tasks drop to the end of the rail; stable sort keeps the API order within both groups.
        let mut ordered: Vec<&DailyJubitTask> = tasks.iter().collect();
        ordered.sort_by_key(|task| task.claimed);
        let cards: Vec<AnyElement> = ordered
            .iter()
            .enumerate()
            .map(|(index, task)| self.tasks_daily_card(task, claiming.as_ref(), index + 1 < ordered.len(), cx))
            .collect();

        let state = self.tasks.as_ref()?;
        let instance = state.instance;
        let card_width = self.tasks_daily_width();
        let content_width = (tasks.len() as f32 * (card_width + 12.0) - 12.0).max(0.0);
        let viewport_width = if state.daily_viewport > 0.0 {
            state.daily_viewport
        } else {
            (self.tasks_width() - self.tasks_padding() * 2.0).max(0.0)
        };
        let max_offset = (content_width - viewport_width).max(0.0);
        let offset = state.daily_offset.clamp(0.0, max_offset);
        let dragging = state.daily_drag.is_some();
        let overflow = max_offset > 2.0;
        let controls = overflow.then(|| {
            div()
                .flex()
                .gap(px(4.0))
                .children([-1_i32, 1].into_iter().map(|direction| {
                    let disabled = if direction < 0 {
                        offset <= 2.0
                    } else {
                        offset >= max_offset - 2.0
                    };
                    div()
                        .id(("daily-rail-control", if direction < 0 { 0_u64 } else { 1 }))
                        .size(px(30.0))
                        .flex_none()
                        .rounded_full()
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(Theme::surface_raised())
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(disabled, |d| d.opacity(0.3))
                        .when(!disabled, |d| {
                            d.cursor_pointer().hover(|d| d.bg(Theme::surface_overlay()))
                        })
                        .child(icon(
                            if direction < 0 {
                                "icons/lucide-chevron-left.svg"
                            } else {
                                "icons/lucide-chevron-right.svg"
                            },
                            16.0,
                            Theme::text_secondary(),
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if disabled {
                                return;
                            }
                            let step = this.tasks_daily_width() + 12.0;
                            if let Some(state) = &mut this.tasks {
                                state.daily_offset =
                                    (state.daily_offset + direction as f32 * step).clamp(0.0, max_offset);
                                state.daily_drag = None;
                            }
                            cx.notify();
                        }))
                }))
        });

        let entity = cx.entity();
        let measure = gpui::canvas(
            move |bounds, _, cx| {
                let width = f32::from(bounds.size.width);
                entity.update(cx, |this, cx| {
                    let Some(state) = this.tasks.as_mut().filter(|state| state.instance == instance) else {
                        return;
                    };
                    let next_offset = state.daily_offset.clamp(0.0, (content_width - width).max(0.0));
                    if (state.daily_viewport - width).abs() > 0.5 || state.daily_offset != next_offset {
                        state.daily_viewport = width;
                        state.daily_offset = next_offset;
                        state.daily_drag = None;
                        cx.notify();
                    }
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        // Same as the store's featured carousel: a plain clipping viewport, never a native
        // scrolling element. No wheel handler or occlusion; wheel events reach the page.
        let rail = div()
            .id("tasks-daily-rail")
            .relative()
            .w_full()
            .overflow_hidden()
            .pt(px(20.0))
            .pb(px(14.0))
            .child(measure)
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _, cx| {
                    if let Some(state) = this.tasks.as_mut() {
                        state.daily_drag = Some((f32::from(event.position.x), state.daily_offset));
                        state.daily_dragged = false;
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                let Some(state) = this.tasks.as_mut() else { return };
                let Some((start_x, start_offset)) = state.daily_drag else {
                    return;
                };
                if !event.dragging() {
                    state.daily_drag = None;
                    cx.notify();
                    return;
                }
                let dx = f32::from(event.position.x) - start_x;
                if dx.abs() >= 4.0 {
                    state.daily_dragged = true;
                }
                state.daily_offset = (start_offset - dx).clamp(0.0, (content_width - state.daily_viewport).max(0.0));
                cx.stop_propagation();
                cx.notify();
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| this.tasks_end_daily_drag(cx)),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| this.tasks_end_daily_drag(cx)),
            )
            .when(dragging, |d| d.cursor(gpui::CursorStyle::ClosedHand))
            .child(
                div()
                    .w(px(content_width))
                    .flex_none()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .ml(px(-offset))
                    .children(cards),
            );

        Some(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .justify_between()
                        .gap(px(12.0))
                        .child(heading)
                        .children(controls),
                )
                .child(rail)
                .into_any_element(),
        )
    }

    /// One daily-task ticket card (React `.dailyCard`): reward tag, icon stub, title/description,
    /// progress meter and the claim button. Height follows the content, without an expanding spacer.
    fn tasks_daily_card(
        &mut self,
        task: &DailyJubitTask,
        claiming: Option<&ItemDailyTaskId>,
        connect_next: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let done = task.claimed;
        // state: 0 in progress, 1 ready, 2 claimed.
        let state = if done {
            2
        } else if task.claimable {
            1
        } else {
            0
        };
        let key = daily_key(&task.id);
        let title = crate::i18n::format(&format!("tasks.daily.{key}.title"), &[]);
        let description = crate::i18n::format(&format!("tasks.daily.{key}.description"), &[]);
        let is_claiming = claiming == Some(&task.id);

        let border = if state == 1 {
            alpha(Theme::accent_primary(), 0.3)
        } else {
            Theme::border_default()
        };
        let bg = if state == 1 {
            mix(Theme::surface_raised(), Theme::accent_primary(), 0.04)
        } else {
            Theme::surface_raised()
        };

        let reward_tag = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .h(px(28.0))
            .rounded(px(5.0))
            .when(state == 1, |d| d.bg(Theme::accent_primary()))
            .when(state != 1, |d| {
                d.border_1()
                    .border_color(Theme::border_default())
                    .bg(Theme::surface_overlay())
            })
            .child(crate::ui::JubitIcon::new().size(20.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::SEMIBOLD)))
                    .text_color(if state == 1 {
                        crate::theme::tw::black()
                    } else if state == 2 {
                        Theme::text_muted()
                    } else {
                        Theme::text_secondary()
                    })
                    .child(s(&format!("+{}", points(task.reward)))),
            );

        let stub_width = if self.tasks_width() <= 520.0 { 48.0 } else { 56.0 };
        let stub = div()
            .w(px(stub_width))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .my(px(12.0))
            .border_r_1()
            .border_color(alpha(Theme::border_strong(), 0.0))
            .child(icon(
                daily_icon(&task.id, done),
                28.0,
                if state == 1 {
                    Theme::accent_primary()
                } else if state == 2 {
                    Theme::text_secondary()
                } else {
                    Theme::text_tertiary()
                },
            ));

        // progress / eligibility + the claim button
        let meter: AnyElement = if !task.eligible {
            div()
                .text_size(px(10.0))
                .text_color(Theme::text_muted())
                .child(s(crate::i18n::tr("tasks.dailyEligibility")))
                .into_any_element()
        } else {
            let progress = task.progress.max(0.0).min(task.target.max(0) as f64);
            let left_label = if done {
                crate::i18n::tr("tasks.claimed").to_owned()
            } else if task.claimable {
                crate::i18n::tr("tasks.claimReady").to_owned()
            } else {
                crate::i18n::tr("tasks.inProgress").to_owned()
            };
            let right_label = if task.target > 1 {
                format!("{progress} / {} {}", task.target, crate::i18n::tr("tasks.minutes"))
            } else {
                format!("{progress} / {}", task.target)
            };
            let fraction = if task.target > 0 {
                progress as f32 / task.target as f32
            } else {
                0.0
            };
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(px(10.0))
                        .text_color(Theme::text_muted())
                        .child(s(&left_label))
                        .child(s(&right_label)),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(4.0))
                        .rounded(px(2.0))
                        .bg(Theme::surface_overlay())
                        .overflow_hidden()
                        .when(state == 2, |d| d.opacity(0.5))
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(fraction.clamp(0.0, 1.0)))
                                .rounded(px(2.0))
                                .bg(Theme::accent_primary()),
                        ),
                )
                .into_any_element()
        };

        let claim_enabled = !done && task.eligible && task.claimable && claiming.is_none();
        let claim_label = if is_claiming {
            crate::i18n::tr("tasks.claiming")
        } else if done {
            crate::i18n::tr("tasks.claimed")
        } else {
            crate::i18n::tr("tasks.claimReward")
        };
        let claim_id = task.id.clone();
        let claim_day = task.day.clone();
        let button = DialogButton::new(("tasks-claim", task_id_hash(&task.id)), claim_label)
            .compact(36.0, 12.0)
            .disabled(!claim_enabled)
            .busy(is_claiming);
        let button = if state == 1 { button.primary() } else { button };
        let button = button.on_click(cx.listener(move |this, event, _, cx| {
            if matches!(event, gpui::ClickEvent::Mouse(_))
                && this.tasks.as_ref().is_some_and(|state| state.daily_dragged)
            {
                return;
            }
            this.claim_task(claim_id.clone(), claim_day.clone(), cx);
        }));

        div()
            .w(px(self.tasks_daily_width()))
            .flex_none()
            .min_h(px(194.0))
            .relative()
            .rounded(px(14.0))
            .border_1()
            .border_color(alpha(border, 0.0))
            .child(ticket::background(stub_width + 0.5, bg, border))
            .when(connect_next, |d| d.child(ticket::connector()))
            .child(div().absolute().top(px(-12.0)).right(px(18.0)).child(reward_tag))
            .child(
                div().w_full().flex().child(stub).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(20.0))
                        .pt(px(20.0))
                        .pb(px(16.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(17.0))
                                .line_height(px(22.95))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(s(&title)),
                        )
                        .child(
                            div()
                                .mt(px(8.0))
                                .mb(px(14.0))
                                .h(px(59.4))
                                .flex_none()
                                .text_size(px(12.0))
                                .line_height(px(19.8))
                                .line_clamp(3)
                                .text_color(Theme::text_tertiary())
                                .child(s(&description)),
                        )
                        .child(meter)
                        .child(div().mt(px(10.0)).child(button)),
                ),
            )
            .into_any_element()
    }

    /// The discovery grid: the invite mission card (wide) + the featured reward card (narrow).
    fn tasks_discovery_grid(&mut self, summary: &ReferralSummary, cx: &mut Context<Self>) -> AnyElement {
        div()
            .w_full()
            .flex()
            .when(self.tasks_width() <= 760.0, |d| d.flex_col())
            .gap(px(18.0))
            .child(div().flex_1().min_w_0().child(self.tasks_mission(summary, cx)))
            .children(self.tasks_featured(summary, cx).map(|card| {
                div()
                    .w(gpui::relative(if self.tasks_width() <= 760.0 {
                        1.0
                    } else {
                        1.0 / 2.45
                    }))
                    .min_w_0()
                    .flex_none()
                    .child(card)
            }))
            .into_any_element()
    }

    /// The invite mission card (React `.mission`): the friends artwork header, title, description,
    /// the per-person reward amount and the invite action, plus the progress line.
    fn tasks_mission(&mut self, summary: &ReferralSummary, cx: &mut Context<Self>) -> AnyElement {
        let per_invite = summary.rules.points_per_invite;
        let qualified = summary.counts.get("qualified").copied().unwrap_or(0);
        let pending = summary.counts.get("pending").copied().unwrap_or(0);

        let visual = div()
            .w_full()
            .h(px(137.0))
            .relative()
            .flex_none()
            .overflow_hidden()
            .rounded_tl(px(13.0))
            .rounded_tr(px(13.0))
            .bg(gpui::rgb(0xd4dfce))
            .child(
                img("tasks/invite-friends.png")
                    .absolute()
                    .right(px(5.0))
                    .bottom(px(-27.0))
                    .w(px(260.0))
                    .h(px(182.0))
                    .object_fit(gpui::ObjectFit::Contain),
            )
            .child(
                div()
                    .absolute()
                    .top(px(14.0))
                    .left(px(16.0))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .px(px(8.0))
                    .h(px(24.0))
                    .rounded(px(6.0))
                    .bg(gpui::rgba(0xf5faefb3))
                    .border_1()
                    .border_color(gpui::rgba(0x7b997a2a))
                    .child(icon("icons/lucide-refresh-cw.svg", 12.0, gpui::rgb(0x456047)))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(gpui::rgb(0x456047))
                            .child(s(crate::i18n::tr("tasks.repeatable"))),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(14.0))
                    .right(px(88.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(10.0))
                    .h(px(36.0))
                    .rounded(px(8.0))
                    .bg(gpui::rgb(0xbded81))
                    .border_1()
                    .border_color(gpui::rgba(0x4f77314a))
                    .child(crate::ui::JubitIcon::new().size(24.0))
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(gpui::rgb(0x2e4921))
                            .child(s(&format!("+{per_invite}"))),
                    ),
            );

        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div().flex().items_center().gap(px(6.0)).child(crate::ui::JubitIcon::new().size(24.0)).child(
                    div()
                        .text_size(px(12.0))
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::SEMIBOLD)))
                        .text_color(Theme::text_secondary())
                        .child(s(&crate::i18n::format(
                            "tasks.perPerson",
                            &[("count", &per_invite.to_string())],
                        ))),
                ),
            )
            .child(
                div()
                    .id("tasks-invite")
                    .h(px(32.0))
                    .px(px(14.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .bg(alpha(Theme::surface_inset(), 0.6))
                    .hover(|style| style.bg(Theme::surface_inset()))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(s(crate::i18n::tr("tasks.inviteAction")))
                    .on_click(cx.listener(|this, _, _, cx| this.tasks_open_referrals(cx))),
            );

        div()
            .w_full()
            .rounded(px(14.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(visual)
            .child(
                div()
                    .p(px(18.0))
                    .flex()
                    .flex_col()
                    .gap(px(7.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(s(crate::i18n::tr("referrals.title"))),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(20.0))
                            .text_color(Theme::text_muted())
                            .child(s(crate::i18n::tr("tasks.inviteDescription"))),
                    )
                    .child(div().mt(px(8.0)).child(footer))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(Theme::text_muted())
                            .child(s(&crate::i18n::format(
                                "tasks.inviteProgress",
                                &[("completed", &qualified.to_string()), ("pending", &pending.to_string())],
                            ))),
                    )
                    .child(
                        div()
                            .mt(px(13.0))
                            .pt(px(12.0))
                            .border_t_1()
                            .border_color(Theme::border_subtle())
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("tasks-conditions")
                                    .cursor_pointer()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .text_size(px(11.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(icon(
                                        if self.tasks.as_ref().is_some_and(|state| state.conditions) {
                                            "icons/lucide-chevron-down.svg"
                                        } else {
                                            "icons/lucide-chevron-right.svg"
                                        },
                                        12.0,
                                        Theme::text_tertiary(),
                                    ))
                                    .child(s(crate::i18n::tr("tasks.conditions")))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(state) = this.tasks.as_mut() {
                                            state.conditions = !state.conditions;
                                        }
                                        cx.notify();
                                    })),
                            )
                            .when(self.tasks.as_ref().is_some_and(|state| state.conditions), |d| {
                                d.child(
                                    div()
                                        .text_size(px(11.0))
                                        .line_height(px(18.7))
                                        .text_color(Theme::text_muted())
                                        .child(s(&crate::i18n::format(
                                            "referrals.rules",
                                            &[
                                                ("days", &summary.rules.min_age_days.to_string()),
                                                ("activeDays", &summary.rules.min_active_days.to_string()),
                                            ],
                                        ))),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .line_height(px(18.7))
                                        .text_color(Theme::text_muted())
                                        .child(s(crate::i18n::tr("referrals.securityNote"))),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }

    /// The featured reward card (React `.featured`): the reward the user can best afford, or the
    /// cheapest. Shows the pass art, a progress bar toward its cost and an "explore rewards" action.
    fn tasks_featured(&mut self, summary: &ReferralSummary, cx: &mut Context<Self>) -> Option<AnyElement> {
        if summary.packages.is_empty() {
            return None;
        }
        let mut sorted = summary.packages.clone();
        sorted.sort_by_key(|reward| reward.cost);
        let affordable: Vec<&ReferralPackage> = sorted.iter().filter(|reward| reward.cost <= summary.balance).collect();
        let featured = affordable.last().copied().cloned().unwrap_or_else(|| sorted[0].clone());
        let ready = summary.balance >= featured.cost;
        let fraction = if featured.cost > 0 {
            (summary.balance as f32 / featured.cost as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };

        Some(
            div()
                .w_full()
                .h_full()
                .rounded(px(14.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(Theme::surface_raised())
                .p(px(19.0))
                .flex()
                .flex_col()
                .gap(px(9.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(icon("icons/solar-gift-bold-duotone.svg", 14.0, Theme::text_muted()))
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(Theme::text_muted())
                                .child(s(crate::i18n::tr("tasks.featuredReward"))),
                        ),
                )
                .child(
                    div()
                        .text_size(px(20.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_primary())
                        .child(s(&crate::i18n::format(
                            "referrals.package",
                            &[("days", &featured.duration_days.to_string())],
                        ))),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(20.0))
                        .text_color(Theme::text_muted())
                        .child(s(crate::i18n::tr(if ready {
                            "tasks.rewardReady"
                        } else {
                            "tasks.rewardGoal"
                        }))),
                )
                .child(
                    div()
                        .mt(px(4.0))
                        .child(reward_art(featured.duration_days, 112.0, false)),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .w_full()
                        .h(px(4.0))
                        .rounded(px(5.0))
                        .bg(Theme::surface_overlay())
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(gpui::relative(fraction))
                                .rounded(px(5.0))
                                .bg(gpui::rgb(0xb5de80)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(px(10.0))
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                        .text_color(Theme::text_muted())
                        .child(s(&points(summary.balance)))
                        .child(s(&points(featured.cost))),
                )
                .child(
                    div().mt(px(2.0)).child(
                        DialogButton::new("tasks-featured-explore", crate::i18n::tr("tasks.exploreRewards"))
                            .compact(36.0, 12.0)
                            .on_click(cx.listener(|this, _, _, cx| this.tasks_set_tab(Tab::Rewards, cx))),
                    ),
                )
                .into_any_element(),
        )
    }

    /// The reward grid (React `.rewardGrid`): all Nexus packages sorted by cost, each with its pass
    /// art, category, title, price and the redeem button (opens the confirmation dialog).
    fn tasks_rewards(&mut self, summary: &ReferralSummary, cx: &mut Context<Self>) -> AnyElement {
        let mut sorted = summary.packages.clone();
        sorted.sort_by_key(|reward| reward.cost);
        let balance = summary.balance;
        let width = self.tasks_content_width();
        let narrow = width < 490.;
        let columns = if narrow { 1 } else if width < 780. { 2 } else { 3 };
        let card_width = ((width + 15.) / columns as f32).floor() - 15.;
        let redeeming = self.tasks.as_ref().map(|state| state.redeeming).unwrap_or(false);

        let cards: Vec<AnyElement> = sorted
            .iter()
            .map(|reward| {
                let affordable = balance >= reward.cost;
                let reward_for_click = reward.clone();
                let button = DialogButton::new(
                    ("tasks-redeem", reward.cost as u64 ^ reward.duration_days as u64),
                    crate::i18n::tr("referrals.redeem"),
                )
                .compact(31.0, 11.0)
                .disabled(!affordable || redeeming)
                .on_click(cx.listener(move |this, _, _, cx| this.tasks_select_reward(reward_for_click.clone(), cx)));
                let remaining = (!affordable).then(|| {
                    div()
                        .mt(px(10.0))
                        .text_size(px(10.0))
                        .text_color(Theme::text_muted())
                        .child(s(&crate::i18n::format(
                            "referrals.remaining",
                            &[("count", &(reward.cost - balance).to_string())],
                        )))
                });
                div()
                    .w(px(card_width.max(1.)))
                    .min_w_0()
                    .flex_none()
                    .min_h(px(if narrow { 162.0 } else { 290.0 }))
                    .flex()
                    .when(!narrow, |d| d.flex_col())
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(Theme::surface_raised())
                    .overflow_hidden()
                    .child(
                        div()
                            .when(narrow, |d| d.w(px(118.0)).flex_none())
                            .when(!narrow, |d| d.w_full())
                            .child(reward_art(
                                reward.duration_days,
                                if narrow {
                                    162.0
                                } else if self.tasks_width() <= 760.0 {
                                    115.0
                                } else {
                                    148.0
                                },
                                true,
                            )),
                    )
                    .child(
                        div()
                            .p(px(if narrow { 15.0 } else { 16.0 }))
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .text_color(Theme::text_muted())
                                    .child(s(crate::i18n::tr("tasks.nexusTime"))),
                            )
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .text_size(px(15.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(s(&crate::i18n::format(
                                        "referrals.package",
                                        &[("days", &reward.duration_days.to_string())],
                                    ))),
                            )
                            .child(
                                div()
                                    .mt(px(12.0))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .flex_wrap()
                                    .child(
                                        div().flex().items_center().gap(px(6.0)).child(crate::ui::JubitIcon::new().size(24.0)).child(
                                            div()
                                                .text_size(px(13.0))
                                                .font(crate::theme::tabular(crate::theme::inter(FontWeight::SEMIBOLD)))
                                                .text_color(Theme::text_primary())
                                                .child(s(&points(reward.cost))),
                                        ),
                                    )
                                    .child(div().w(px(90.0)).flex_none().child(button)),
                            )
                            .children(remaining),
                    )
                    .into_any_element()
            })
            .collect();

        div()
            .debug_selector(|| "tasks-packages".into())
            .w(px(width))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(self.tasks_section_heading(
                crate::i18n::tr("tasks.rewards"),
                crate::i18n::tr("tasks.rewardsDescription"),
                None,
                cx,
            ))
            .child(
                div()
                    .w(px(width))
                    .grid()
                    .grid_cols(columns)
                    .gap(px(15.0))
                    .children(cards),
            )
            .child(
                div()
                    .mt(px(3.0))
                    .text_size(px(11.0))
                    .line_height(px(18.0))
                    .text_color(Theme::text_muted())
                    .child(s(crate::i18n::tr("referrals.rewardHint"))),
            )
            .into_any_element()
    }

    /// The Jubit history list (React `.history`): a bordered card of entries, or an empty line.
    fn tasks_history(&self, summary: &ReferralSummary) -> AnyElement {
        let heading = div()
            .text_size(px(16.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_primary())
            .child(s(crate::i18n::tr("referrals.history")));

        let body: AnyElement = if summary.entries.is_empty() {
            div()
                .text_size(px(13.0))
                .text_color(Theme::text_muted())
                .child(s(crate::i18n::tr("referrals.noHistory")))
                .into_any_element()
        } else {
            let rows: Vec<AnyElement> = summary
                .entries
                .iter()
                .enumerate()
                .map(|(i, entry)| {
                    let gain = entry.amount > 0.0;
                    let title = if gain
                        && matches!(
                            entry.kind,
                            Some(crate::rest::referrals::ReferralSummaryEntriesKind::Task)
                        ) {
                        entry
                            .task_id
                            .as_ref()
                            .map(|id| crate::i18n::format(&format!("tasks.daily.{}.title", daily_key(id)), &[]))
                            .unwrap_or_else(|| crate::i18n::tr("tasks.dailyReward").to_owned())
                    } else if gain {
                        crate::i18n::tr(
                            if matches!(
                                entry.kind,
                                Some(crate::rest::referrals::ReferralSummaryEntriesKind::Signup)
                            ) {
                                "referrals.signupReward"
                            } else {
                                "referrals.earned"
                            },
                        )
                        .to_owned()
                    } else {
                        crate::i18n::tr("referrals.spent").to_owned()
                    };
                    let date = format_day(&entry.created_at);
                    let amount = format!("{}{}", if gain { "+" } else { "−" }, points(entry.amount.abs() as i64));
                    div()
                        .w_full()
                        .h(px(55.0))
                        .flex()
                        .items_center()
                        .gap(px(11.0))
                        .px(px(15.0))
                        .when(i > 0, |d| d.border_t_1().border_color(Theme::border_subtle()))
                        .child(
                            div()
                                .size(px(30.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(9.0))
                                .bg(Theme::surface_overlay())
                                .child(icon(
                                    if gain {
                                        "icons/solar-stars-bold-duotone.svg"
                                    } else {
                                        "icons/lucide-arrow-up-right.svg"
                                    },
                                    15.0,
                                    Theme::text_tertiary(),
                                )),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .line_height(px(16.0))
                                        .text_color(Theme::text_secondary())
                                        .truncate()
                                        .child(s(&title)),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.0))
                                        .line_height(px(14.0))
                                        .text_color(Theme::text_muted())
                                        .child(s(&date)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                                .text_color(Theme::text_secondary())
                                .child(s(&amount)),
                        )
                        .into_any_element()
                })
                .collect();
            div()
                .w_full()
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(Theme::surface_raised())
                .overflow_hidden()
                .flex()
                .flex_col()
                .children(rows)
                .into_any_element()
        };

        let anchor = self.tasks.as_ref().map(|state| {
            let jump = state.history_jump.clone();
            let scroll = state.scroll.clone();
            gpui::canvas(
                move |bounds, window, _| {
                    if jump.replace(false) {
                        let top = bounds.origin.y - scroll.bounds().origin.y;
                        let offset = scroll.offset();
                        scroll.set_offset(gpui::point(offset.x, offset.y - top + px(20.0)));
                        window.refresh();
                    }
                },
                |_, _, _, _| {},
            )
            .h(px(0.0))
            .w_full()
        });
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .children(anchor)
            .child(div().w_full().h(px(1.0)).bg(Theme::border_subtle()))
            .child(heading)
            .child(body)
            .into_any_element()
    }

    /// The redeem confirmation dialog (React `Dialog` at the bottom of `TasksContent`).
    pub fn tasks_redeem_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.tasks.as_ref()?;
        let reward = state.selected.clone()?;
        let redeeming = state.redeeming;
        let error = state.error.clone();
        let dismiss = cx.entity();

        Some(
            Dialog::new("tasks-redeem-dialog")
                .plain()
                .show_close(false)
                .max_width(448.0)
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |this, cx| this.tasks_dismiss_redeem(cx));
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(
                            dialog_header()
                                .gap(px(6.0))
                                .child(dialog_title(crate::i18n::tr("referrals.confirmTitle"), 18.0))
                                .child(dialog_description(
                                    crate::i18n::format(
                                        "referrals.confirmDescription",
                                        &[
                                            ("days", &reward.duration_days.to_string()),
                                            ("count", &reward.cost.to_string()),
                                        ],
                                    ),
                                    14.0,
                                )),
                        )
                        .when(!error.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_size(px(14.0))
                                    .text_color(Theme::destructive())
                                    .child(s(&error)),
                            )
                        })
                        .child(
                            dialog_footer()
                                .justify_end()
                                .child(
                                    div().w(px(100.0)).child(
                                        DialogButton::new("tasks-redeem-cancel", crate::i18n::tr("referrals.cancel"))
                                            .outline()
                                            .disabled(redeeming)
                                            .on_click(cx.listener(|this, _, _, cx| this.tasks_dismiss_redeem(cx))),
                                    ),
                                )
                                .child(
                                    div().w(px(160.0)).child(
                                        DialogButton::new(
                                            "tasks-redeem-confirm",
                                            crate::i18n::tr(if redeeming {
                                                "referrals.redeeming"
                                            } else {
                                                "referrals.confirm"
                                            }),
                                        )
                                        .primary()
                                        .busy(redeeming)
                                        .on_click(cx.listener(|this, _, _, cx| this.tasks_redeem_confirm(cx))),
                                    ),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn tasks_open_referrals(&mut self, cx: &mut Context<Self>) {
        self.open_settings(cx);
        self.settings_select_tab(crate::user_settings::Tab::Referrals, cx);
    }
    fn tasks_end_daily_drag(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = &mut self.tasks {
            if state.daily_drag.take().is_some() {
                cx.notify();
            }
        }
    }

    fn tasks_daily_width(&self) -> f32 {
        let width = self.tasks_width();
        if width <= 520.0 {
            (width - 70.0).clamp(286.0, 340.0)
        } else {
            let count = self
                .tasks
                .as_ref()
                .and_then(|state| match &state.data {
                    Fetch::Ready(summary) => summary.daily_tasks.as_ref().map(Vec::len),
                    _ => None,
                })
                .unwrap_or(3)
                .max(1) as f32;
            ((width - self.tasks_padding() * 2.0 - 12.0 * (count - 1.0)) / count).max(340.0)
        }
    }
    pub(crate) fn tasks_width(&self) -> f32 {
        (self.viewport_w - self.panel_width(self.viewport_w, self.nav_vertical(), false)).max(1.0)
    }
    pub(crate) fn tasks_content_width(&self) -> f32 {
        (self.tasks_width() - 2. * self.tasks_padding()).floor().max(1.)
    }

    fn tasks_padding(&self) -> f32 {
        if self.tasks_width() <= 760.0 {
            16.0
        } else if self.viewport_w <= 1080.0 {
            22.0
        } else {
            32.0
        }
    }
}

fn next_instance() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// A Nexus-pass artwork tile (Slint `RewardArt` + `NexusPass`): a soft backdrop with a tilted pass
/// card showing the brand and duration. `with_bg` fills the soft backdrop (reward grid); the
/// featured card draws it transparent.
fn reward_art(days: i64, height: f32, with_bg: bool) -> AnyElement {
    let t = tier(days);
    let scale = if with_bg && height >= 160.0 {
        0.72
    } else if with_bg && height <= 115.0 {
        0.83
    } else {
        1.0
    };
    let pass = if let Some(path) = artwork::pass_png(days, !with_bg) {
        Some(
            img(path)
                .w(px(210.0 * scale))
                .h(px(132.0 * scale))
                .object_fit(gpui::ObjectFit::Contain)
                .into_any_element(),
        )
    } else {
        artwork::pass(days).map(|image| {
            let scale = if with_bg { scale } else { 131.0 / 145.0 };
            img(image)
                .w(px(210.0 * scale))
                .h(px(132.0 * scale))
                .object_fit(gpui::ObjectFit::Contain)
                .into_any_element()
        })
    };

    div()
        .w_full()
        .h(px(height))
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .when(with_bg, |d| {
            d.bg(gpui::rgb(reward_art_bg(t)))
                .rounded_tl(px(13.0))
                .when(height < 160.0, |d| d.rounded_tr(px(13.0)))
                .when(height >= 160.0, |d| d.rounded_bl(px(13.0)))
        })
        .relative()
        .children(pass)
        .into_any_element()
}

/// Retained per package until its redemption succeeds, so network retries stay idempotent.
fn gen_idempotency_key() -> String {
    format!("gpui-{:032x}", rand::random::<u128>())
}

/// "HH:MM" in the user's local time (React `toLocaleTimeString` with hour/minute).
fn format_clock(value: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|time| time.with_timezone(&chrono::Local).format("%H:%M").to_string())
        .unwrap_or_default()
}

/// A short local date (React `toLocaleDateString`): "dd.mm.yyyy".
pub(crate) fn format_day(value: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|time| crate::dates::date(&time.with_timezone(&chrono::Local), crate::dates::DateStyle::Short))
        .unwrap_or_default()
}

/// A stable element-id hash for a daily task id.
fn task_id_hash(id: &ItemDailyTaskId) -> u64 {
    match id {
        ItemDailyTaskId::DailyLogin => 1,
        ItemDailyTaskId::DailyMessages => 2,
        ItemDailyTaskId::DailyVoice => 3,
        ItemDailyTaskId::Other => 4,
    }
}
