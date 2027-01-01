//! The home dashboard page (`components/app/home/dashboard/Dashboard.tsx` + `TodosWidget.tsx`,
//! `NoteWidget.tsx`, `ScheduledWidget.tsx`, `QuickAccessWidget.tsx`, `model.ts`; visual reference
//! `jubbio-native/ui/home.slint` `Dashboard`).
//!
//! The persisted React widget workspace is rendered natively.
use crate::home::{Fetch, HomeView};
use crate::ui::tooltip::SimpleTooltip;
mod art;
mod clock_shadow;
mod content;
pub(crate) mod editor;
pub(crate) mod empty;
mod extras;
mod focus;
mod links;
mod scene;
mod weather;
mod workspace;
use crate::input::{Edited, Submit, TextInput};
use crate::rest::scheduled_messages::{ScheduledMessage, ScheduledMessageStatus};
use crate::rest::settings_model::DashboardTodo;
use crate::theme::Theme;
use gpui::{AnyElement, Context, Entity, FontWeight, Rgba, ScrollHandle, SharedString, Window, div, prelude::*, px};

/// Bound from React (`model.ts`): the dashboard keeps at most this many todos.
const MAX_TODOS: usize = 100;
/// Bound from React (`model.ts`): the note is capped at this many characters.
const MAX_NOTE_LENGTH: usize = 4000;
const DASHBOARD_SIDE_PADDING: f32 = 20.0;
const DASHBOARD_CARD_RADIUS: f32 = 22.0;

/// The loaded dashboard settings (React `DashboardSettings`, reduced to what this page uses).
#[derive(Clone, Default)]
pub struct DashboardSettings {
    pub todos: Vec<DashboardTodo>,
    pub notes: String,
    pub widgets: Vec<crate::rest::settings_model::DashboardWidget>,
    pub links: Vec<crate::rest::settings_model::DashboardLink>,
    pub hide_task_widget: bool,
    /// `appearance.clockFormat` is "12h" (the clock widget shows AM/PM).
    pub clock_12h: bool,
}

/// The loaded scheduled-message list.
#[derive(Clone, Default)]
pub struct ScheduledData {
    pub items: Vec<ScheduledMessage>,
}

/// A simple two-colour card palette, pulled verbatim from the Slint client (`DashboardCard`).
#[derive(Clone, Copy)]
struct CardColors {
    fill: Rgba,
    ink: Rgba,
}

const TODOS: CardColors = CardColors {
    fill: Rgba {
        r: 0.953,
        g: 0.929,
        b: 0.863,
        a: 1.0,
    },
    ink: Rgba {
        r: 0.188,
        g: 0.176,
        b: 0.145,
        a: 1.0,
    },
}; // #f3eddc / #302d25
const QUICK: CardColors = CardColors {
    fill: Rgba {
        r: 0.875,
        g: 0.835,
        b: 0.937,
        a: 1.0,
    },
    ink: Rgba {
        r: 0.196,
        g: 0.145,
        b: 0.263,
        a: 1.0,
    },
}; // #dfd5ef / #322543
const SERVERS: CardColors = CardColors {
    fill: Rgba {
        r: 0.816,
        g: 0.890,
        b: 0.847,
        a: 1.0,
    },
    ink: Rgba {
        r: 0.125,
        g: 0.227,
        b: 0.196,
        a: 1.0,
    },
}; // #d0e3d8 / #203a32
const NOTE: CardColors = CardColors {
    fill: Rgba {
        r: 0.929,
        g: 0.788,
        b: 0.682,
        a: 1.0,
    },
    ink: Rgba {
        r: 0.298,
        g: 0.188,
        b: 0.145,
        a: 1.0,
    },
}; // #edc9ae / #4c3025
const SCHED: CardColors = CardColors {
    fill: Rgba {
        r: 0.145,
        g: 0.216,
        b: 0.357,
        a: 1.0,
    },
    ink: Rgba {
        r: 0.941,
        g: 0.953,
        b: 1.0,
        a: 1.0,
    },
}; // #25375b / #f0f3ff
const ONLINE: CardColors = CardColors {
    fill: Rgba {
        r: 0.188,
        g: 0.169,
        b: 0.220,
        a: 1.0,
    },
    ink: Rgba {
        r: 0.965,
        g: 0.937,
        b: 1.0,
        a: 1.0,
    },
}; // #302b38 / #f6efff

fn s(text: &str) -> SharedString {
    SharedString::from(text.to_owned())
}

fn tr(key: &'static str) -> SharedString {
    s(crate::i18n::tr(key))
}

/// Blend a colour over the card's ink at the given alpha (for row dividers, hover fills).
/// `toLocaleDateString(lang, { day: 'numeric', month: 'short' })` of a `YYYY-MM-DD` day.
fn short_date(day: &str) -> String {
    let mut parts = day.split('-');
    let (year, month, date) = (
        parts.next().and_then(|y| y.parse::<i32>().ok()),
        parts.next().and_then(|m| m.parse::<u32>().ok()),
        parts.next().and_then(|d| d.parse::<u32>().ok()),
    );
    match (year, month, date) {
        (Some(y), Some(m), Some(d)) if (1..=12).contains(&m) && (1..=31).contains(&d) => {
            crate::dates::label(crate::dates::Ymd { y, m, d }, crate::dates::DateStyle::DayMonth)
        }
        _ => day.to_owned(),
    }
}

fn ink_alpha(ink: Rgba, a: f32) -> Rgba {
    Rgba { a, ..ink }
}

/// Read only the dashboard subtree. An unrelated setting or malformed entry
/// must not invalidate the other cards in a user's saved layout.
fn parse_settings(settings: &serde_json::Value) -> DashboardSettings {
    let home = settings
        .pointer("/mobile/home")
        .filter(|v| v.is_object())
        .unwrap_or(&settings["home"]);
    let board = &home["dashboard"];
    let entries = |key: &str| board[key].as_array().into_iter().flatten();
    let widgets = entries("widgets")
        .filter_map(|item| {
            let id = item["id"].as_str()?;
            let string = |key: &str| item[key].as_str().map(str::to_owned);
            Some(crate::rest::settings_model::DashboardWidget {
                id: id.into(),
                width: string("width").unwrap_or_default(),
                palette: string("palette"),
                appearance: string("appearance"),
                density: string("density"),
                anchor: serde_json::from_value(item["anchor"].clone()).ok(),
                show_clock_face: item["showClockFace"].as_bool(),
            })
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    let todos = entries("todos")
        .take(MAX_TODOS)
        .filter_map(|item| {
            let id = item["id"].as_str()?;
            let title = item["title"].as_str()?.trim();
            if id.is_empty() || id.len() > 64 || title.is_empty() || !seen.insert(id) {
                return None;
            }
            Some(DashboardTodo {
                id: id.into(),
                title: title.chars().take(280).collect(),
                done: item["done"].as_bool().unwrap_or(false),
                due: item["due"]
                    .as_str()
                    .filter(|s| {
                        s.len() == 10
                            && chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok_and(|d| d.to_string() == *s)
                    })
                    .map(str::to_owned),
            })
        })
        .collect();
    seen.clear();
    let links = entries("links")
        .take(12)
        .filter_map(|item| {
            let id = item["id"].as_str()?;
            let url = extras::valid_link(item["url"].as_str()?)?;
            if id.is_empty() || id.len() > 64 || !seen.insert(id) {
                return None;
            }
            let title = item["title"].as_str().unwrap_or("").trim();
            Some(crate::rest::settings_model::DashboardLink {
                id: id.into(),
                title: if title.is_empty() {
                    url.host_str()?.trim_start_matches("www.").into()
                } else {
                    title.chars().take(60).collect()
                },
                url: url.to_string(),
            })
        })
        .collect();
    DashboardSettings {
        todos,
        notes: board["notes"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(MAX_NOTE_LENGTH)
            .collect(),
        widgets: workspace::normalize_widgets(widgets),
        links,
        hide_task_widget: board["hideTaskWidget"].as_bool().unwrap_or(false),
        clock_12h: settings.pointer("/appearance/clockFormat").and_then(|v| v.as_str()) == Some("12h"),
    }
}

/// Open state of the dashboard page.
pub struct DashboardState {
    loaded_on_open: bool,
    pub(crate) year: Option<crate::account_suggestions::Year>,
    pub(crate) year_hover: crate::account_suggestions::BannerHover,
    /// The page shows the invitation instead of widgets.
    empty: bool,
    ghosts: empty::Ghosts,
    pub settings: Fetch<DashboardSettings>,
    pub scheduled: Fetch<ScheduledData>,
    /// The "add a todo" input (React `TodosWidget` `title`).
    pub todo_input: Entity<TextInput>,
    /// The note scratchpad input (React `NoteWidget`).
    pub note_input: Entity<TextInput>,
    /// The last persisted note text, so the status line can show saved vs unsaved.
    pub note_saved: String,
    /// "kaydedildi" / "kaydedilmedi": whether the note draft matches what was last saved.
    pub note_dirty: bool,
    note_saving: bool,
    note_synced: bool,
    /// The last save of the note failed (React status `error`).
    note_failed: bool,
    /// A scheduled-message request failed while the list is shown (React `error`).
    scheduled_error: bool,
    note_task: Option<gpui::Task<()>>,
    /// A persist write is in flight (todos or note): disables the inputs/buttons.
    pub saving: bool,
    draft: Option<Vec<crate::rest::settings_model::DashboardWidget>>,
    library: bool,
    rendering_widget: Option<crate::rest::settings_model::DashboardWidget>,
    /// The width in px of the card being built (the quick-access grid fills it in columns).
    rendering_width: f32,
    dragged: Option<workspace::Drag>,
    resize: Option<workspace::WidgetResize>,
    focus_end: Option<std::time::Instant>,
    focus_remaining: u64,
    focus_mode: usize,
    focus_sessions: u32,
    ticker: bool,
    focus_durations: [u64; 3],
    claiming: Option<String>,
    weather: Option<crate::rest::components::app::home::dashboard::weather_widget::Forecast>,
    weather_place: Option<crate::rest::components::app::home::dashboard::weather_widget::Place>,
    weather_input: Entity<TextInput>,
    weather_choices: Vec<extras::Place>,
    weather_revision: u64,
    weather_search: Option<gpui::Task<()>>,
    weather_refresh: Option<gpui::Task<()>>,
    weather_started: bool,
    weather_searching: bool,
    preview_activity: bool,
    scene_start: std::time::Instant,
    scene_pending: std::rc::Rc<std::cell::Cell<bool>>,
    preview_seconds: Option<f32>,
    preview_time: Option<chrono::DateTime<chrono::Local>>,
    weather_busy: bool,
    weather_error: Option<&'static str>,
    extra_loading: bool,
    live_data: serde_json::Value,
    quests_data: serde_json::Value,
    link_title: Entity<TextInput>,
    link_url: Entity<TextInput>,
    link_dialog: bool,
    editor: Option<editor::Editor>,
    pub scroll: ScrollHandle,
}

impl DashboardState {
    pub fn new(cx: &mut Context<HomeView>) -> Self {
        let todo_input =
            cx.new(|cx| TextInput::new(crate::i18n::tr("dashboard.todoPlaceholder"), false, cx).with_max_len(280));
        cx.subscribe(&todo_input, |this, _, _: &Submit, cx| this.dashboard_add_todo(cx))
            .detach();
        let note_input = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("dashboard.note.placeholder"), false, cx)
                .with_multiline()
                .with_text_size(17.0)
                .with_multiline_height(32.0)
                .with_max_len(MAX_NOTE_LENGTH)
        });
        // Each edit marks the note dirty so the card header reflects "kaydedilmedi".
        cx.subscribe(&note_input, |this, _, _: &Edited, cx| {
            if let Some(state) = this.home_dash.as_mut() {
                let draft = state.note_input.read(cx).text().to_owned();
                state.note_dirty = draft != state.note_saved;
                state.note_synced = false;
                state.note_failed = false;
                cx.notify();
            }
            let task = cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(800))
                    .await;
                let _ = this.update(cx, |this, cx| this.dashboard_save_note(cx));
            });
            if let Some(state) = this.home_dash.as_mut() {
                state.note_task = Some(task);
            }
        })
        .detach();
        let weather_input = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("dashboard.weather.empty"), false, cx)
                .with_max_len(80)
                .with_text_size(14.0)
                .with_colors(gpui::rgb(0xffffff), gpui::rgba(0xffffffb3))
        });
        cx.subscribe(&weather_input, |this, _, _: &Edited, cx| {
            let Some(state) = this.home_dash.as_mut() else { return };
            state.weather_revision = state.weather_revision.wrapping_add(1);
            state.weather_choices.clear();
            state.weather_error = None;
            state.weather_busy = false;
            state.weather_search = None;
            if state.weather_input.read(cx).text().trim().chars().count() >= 2 {
                state.weather_search = Some(cx.spawn(async move |this, cx| {
                    gpui::Timer::after(std::time::Duration::from_millis(300)).await;
                    let _ = this.update(cx, |this, cx| this.dashboard_weather(cx));
                }));
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&weather_input, |this, _, _: &Submit, cx| this.dashboard_weather(cx))
            .detach();
        Self {
            loaded_on_open: false,
            settings: Fetch::Loading,
            scheduled: Fetch::Loading,
            todo_input,
            note_input,
            note_saved: String::new(),
            note_dirty: false,
            note_saving: false,
            note_synced: false,
            note_failed: false,
            scheduled_error: false,
            note_task: None,
            saving: false,
            draft: None,
            library: false,
            rendering_widget: None,
            rendering_width: 0.0,
            dragged: None,
            resize: None,
            focus_end: None,
            focus_remaining: focus::load().durations[0] * 60,
            focus_mode: 0,
            focus_sessions: focus::load().sessions,
            ticker: false,
            focus_durations: focus::load().durations,
            claiming: None,
            weather: None,
            weather_place: None,
            extra_loading: false,
            live_data: serde_json::Value::Null,
            quests_data: serde_json::Value::Null,
            weather_input,
            weather_choices: Vec::new(),
            weather_revision: 0,
            weather_search: None,
            weather_refresh: None,
            weather_started: false,
            weather_searching: false,
            preview_activity: false,
            scene_start: std::time::Instant::now(),
            scene_pending: Default::default(),
            preview_seconds: None,
            preview_time: None,
            weather_busy: false,
            weather_error: None,
            link_title: cx.new(|cx| TextInput::new(crate::i18n::tr("dashboard.links.titlePlaceholder"), false, cx)),
            link_url: cx.new(|cx| TextInput::new("https://", false, cx)),
            link_dialog: false,
            editor: None,
            year: None,
            year_hover: Default::default(),
            empty: false,
            ghosts: Default::default(),
            scroll: ScrollHandle::new(),
        }
    }
}

/// Dashboard CSS linkIn, with a stagger per row. Keep layout and hit targets stable.
fn card_entry<E: gpui::IntoElement + gpui::Styled + 'static>(row: E, id: String, delay: u64) -> AnyElement {
    use gpui::AnimationExt;
    let duration = 380 + delay;
    row.with_animation(
        SharedString::from(id),
        gpui::Animation::new(std::time::Duration::from_millis(duration)),
        move |row, elapsed| {
            let t = ((elapsed * duration as f32 - delay as f32) / 380.).clamp(0., 1.);
            // cubic-bezier(.2,.8,.2,1)
            let mut u = t;
            for _ in 0..5 {
                let x = u * (0.6 + u * (u - 0.6));
                u = (u - (x - t) / (0.6 - 1.2 * u + 3. * u * u)).clamp(0., 1.);
            }
            let opacity = u * (2.4 + u * (0.4 * u - 1.8));
            row.relative()
                .top(px(8. * (1. - opacity)))
                .opacity(opacity.clamp(0., 1.))
        },
    )
    .into_any_element()
}

fn card_glass() -> gpui::Background {
    gpui::linear_gradient(
        145.,
        gpui::linear_color_stop(gpui::rgba(0xffffff30), 0.),
        gpui::linear_color_stop(gpui::rgba(0xffffff12), 1.),
    )
    .into()
}

impl HomeView {
    pub(crate) fn dashboard_is_open(&self) -> bool {
        self.home_dash.as_ref().is_some_and(|state| state.loaded_on_open)
    }

    /// Compare any subset of the nine non-landscape cards without loading an account.
    pub(crate) fn bench_dashboard_widgets(&mut self, cx: &mut Context<Self>) {
        use serde_json::json;
        let mut state = DashboardState::new(cx);
        state.loaded_on_open = true;
        state.scheduled = Fetch::Ready(ScheduledData::default());
        state.live_data = json!({"creators":[]});
        state.quests_data = json!({"code":"preview","rules":{"pointsPerInvite":10},
            "dailyTasks":[{"id":"daily-messages","reward":5,"target":10,"progress":4,"eligible":true}]});
        let cards = std::env::var("JUBBIO_BENCH_WIDGETS")
            .unwrap_or_else(|_| "todos,quickAccess,note,scheduled,activity,links,quests,liveFeed,focus".into());
        let density = std::env::var("JUBBIO_BENCH_DENSITY").unwrap_or_else(|_| "comfortable".into());
        let widgets = cards
            .split(',')
            .map(|id| json!({"id":id,"width":"small","density":density}))
            .collect::<Vec<_>>();
        let mut data = parse_settings(&json!({"home":{"dashboard":{"widgets":widgets}}}));
        if std::env::var_os("JUBBIO_BENCH_FILLED").is_some() {
            state.preview_activity = true;
            state.live_data = json!({"creators":[{"name":"Jubbio","stream_title":"Canlı sohbet"}]});
            state.scheduled = Fetch::Ready(ScheduledData {
                items: vec![ScheduledMessage {
                    id: "preview".into(),
                    channel_id: "preview".into(),
                    content: "Toplantı notlarını paylaş.".into(),
                    scheduled_at: (chrono::Utc::now() + chrono::Duration::days(1)).to_rfc3339(),
                    status: ScheduledMessageStatus::Pending,
                    ..Default::default()
                }],
            });
            data.notes = "Bugün yapılacaklar\nToplantı notlarını gözden geçir.".into();
            state.note_saved = data.notes.clone();
            state.note_input.update(cx, |input, cx| input.set_text(&data.notes, cx));
            data.todos = ["Proje notlarını düzenle", "Toplantıya hazırlan", "Sunumu paylaş"]
                .into_iter()
                .enumerate()
                .map(|(i, title)| DashboardTodo {
                    id: i.to_string(),
                    title: title.into(),
                    done: i == 2,
                    due: None,
                })
                .collect();
            data.links = ["github.com", "youtube.com", "spotify.com"]
                .into_iter()
                .enumerate()
                .map(|(i, host)| crate::rest::settings_model::DashboardLink {
                    id: i.to_string(),
                    title: host.into(),
                    url: format!("https://{host}"),
                })
                .collect();
        }
        if std::env::var_os("JUBBIO_BENCH_EDIT").is_some() {
            state.draft = Some(data.widgets.clone());
            state.library = std::env::var_os("JUBBIO_BENCH_LIBRARY").is_some();
        }
        state.settings = Fetch::Ready(data);
        self.home_dash = Some(state);
    }

    /// Deterministic offline fixture for comparing both cards with the web at dawn.
    pub(crate) fn bench_dashboard_scenes(&mut self, cx: &mut Context<Self>) {
        let condition = std::env::var("JUBBIO_SCENE_WEATHER").ok();
        let density = std::env::var("JUBBIO_SCENE_DENSITY").unwrap_or_else(|_| "compact".into());
        self.dashboard_scene_example(condition, &density, cx);
    }

    pub(crate) fn dashboard_scene_example(&mut self, condition: Option<String>, density: &str, cx: &mut Context<Self>) {
        use chrono::TimeZone;
        let mut state = DashboardState::new(cx);
        state.loaded_on_open = true;
        state.weather_started = true;
        state.preview_time = chrono::Local.with_ymd_and_hms(2026, 12, 19, 6, 26, 0).single();
        state.preview_seconds = std::env::var("JUBBIO_SCENE_SECONDS").ok().and_then(|v| v.parse().ok());
        if let Some(condition) = condition {
            let mut forecast: serde_json::Value =
                serde_json::from_str(include_str!("dashboard/preview_forecast.json")).unwrap();
            forecast["condition"] = condition.into();
            forecast["day"] = std::env::var_os("JUBBIO_SCENE_NIGHT").is_none().into();
            state.weather = serde_json::from_value(forecast).ok();
            state.weather_place = Some(extras::Place {
                name: "İstanbul".into(),
                region: None,
                lat: 41.,
                lon: 29.,
            });
        }
        state.settings = Fetch::Ready(parse_settings(&serde_json::json!({"home":{"dashboard":{"widgets":[
            {"id":"weather","width":"small","density":density},
            {"id":"clock","width":"wide","density":"compact"}
        ]}}})));
        self.home_dash = Some(state);
    }

    /// Only paint the public layout while the saved session is unverified.
    /// Keep cards with private content behind the normal loading placeholders.
    pub(crate) fn preview_initial_home(&mut self, cx: &mut Context<Self>) {
        let mut state = DashboardState::new(cx);
        if let Some(me) = self.display_me() {
            let settings = parse_settings(&me.settings);
            if settings.widgets.is_empty() {
                state.settings = Fetch::Ready(settings);
            }
        }
        self.home_dash = Some(state);
    }

    /// Session restore already fetched /auth/me. Use that authoritative document
    /// for the first frame. Later visits still refresh edits from other clients.
    pub(crate) fn open_initial_home(&mut self, cx: &mut Context<Self>) {
        self.prepare_route(&crate::navigation::Route::Home, cx);
        let Some(me) = self.data().map(|data| &data.me) else { return };
        let settings = parse_settings(&me.settings);
        let mut state = self.home_dash.take().filter(|s| !s.loaded_on_open)
            .unwrap_or_else(|| DashboardState::new(cx));
        state.loaded_on_open = true;
        state.note_saved = settings.notes.clone();
        state.note_input.update(cx, |input, cx| input.set_text(&settings.notes, cx));
        state.settings = Fetch::Ready(settings);
        self.home_dash = Some(state);
        self.dashboard_load_extra(cx);
        self.load_scheduled_cards(cx);
        self.sync_gateway_subscriptions();
        cx.notify();
    }

    /// Opens the dashboard page and loads it if not already loaded.
    pub fn open_home(&mut self, cx: &mut Context<Self>) {
        self.prepare_route(&crate::navigation::Route::Home, cx);
        let state = self.home_dash.get_or_insert_with(|| DashboardState::new(cx));
        if !state.loaded_on_open {
            state.loaded_on_open = true;
            self.load_home_dash(cx);
        }
        self.sync_gateway_subscriptions();
        cx.notify();
    }

    // The gateway starts after sign-in and changes its generation while the first
    // dashboard requests are in flight. Scope replies to the actual page instead.
    fn dashboard_request<T: Send + 'static>(
        &self,
        work: impl FnOnce(crate::app_api::AppApi) -> Result<T, crate::api::ApiError> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<T, crate::api::ApiError>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let Some(page) = self.home_dash.as_ref().map(|s| s.todo_input.entity_id()) else {
            return;
        };
        let task = cx.background_spawn(async move { crate::app_api::AppApi::for_session(session, 0).and_then(work) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .home_dash
                    .as_ref()
                    .is_some_and(|s| s.todo_input.entity_id() == page)
                {
                    done(this, result, cx);
                }
            });
        })
        .detach();
    }

    /// Fetches the settings document and the scheduled-message list on background threads.
    fn load_home_dash(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_mut() else { return };
        state.settings = Fetch::Loading;
        state.scheduled = Fetch::Loading;
        self.dashboard_request(
            |api| Ok(parse_settings(&api.current_user()?.settings)),
            |this, result, cx| {
                let Some(state) = this.home_dash.as_mut() else { return };
                match result {
                    Ok(data) => {
                        if !state.note_dirty {
                            state.note_saved = data.notes.clone();
                            state.note_input.update(cx, |input, cx| input.set_text(&data.notes, cx));
                        }
                        state.settings = Fetch::Ready(data);
                        this.dashboard_load_extra(cx);
                    }
                    Err(error) => state.settings = Fetch::Failed(error.message),
                }
                cx.notify();
            },
            cx,
        );
        self.load_scheduled_cards(cx);
    }

    fn load_scheduled_cards(&mut self, cx: &mut Context<Self>) {
        self.dashboard_request(
            |api| crate::rest::scheduled_messages::list_scheduled_messages(&api),
            |this, result, cx| {
                let Some(state) = this.home_dash.as_mut() else { return };
                state.scheduled_error = false;
                state.scheduled = match result {
                    Ok(data) => Fetch::Ready(ScheduledData { items: data.items }),
                    Err(error) => Fetch::Failed(error.message),
                };
                cx.notify();
            },
            cx,
        );
    }

    fn persist_todos(&mut self, todos: Vec<DashboardTodo>, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_mut().filter(|s| !s.saving) else {
            return;
        };
        let Fetch::Ready(data) = &mut state.settings else {
            return;
        };
        let previous = std::mem::replace(&mut data.todos, todos.clone());
        state.saving = true;
        cx.notify();
        self.dashboard_request(
            move |api| api.save_dashboard(&serde_json::json!({ "todos": todos })),
            move |this, result, cx| {
                let Some(state) = this.home_dash.as_mut() else { return };
                state.saving = false;
                if result.is_err() {
                    if let Fetch::Ready(data) = &mut state.settings {
                        data.todos = previous;
                    }
                    this.toast(
                        crate::auth::ToastKind::Error,
                        crate::i18n::tr("dashboard.saveFailed"),
                        "",
                        cx,
                    );
                }
                cx.notify();
            },
            cx,
        );
    }

    fn dashboard_add_todo(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_ref() else { return };
        if state.saving || state.draft.is_some() {
            return;
        }
        let title = state.todo_input.read(cx).text().trim().to_owned();
        let mut todos = match &state.settings {
            Fetch::Ready(data) => data.todos.clone(),
            _ => return,
        };
        if title.is_empty() || todos.len() >= MAX_TODOS {
            return;
        }
        todos.push(DashboardTodo {
            id: gen_todo_id(),
            title: title.chars().take(280).collect(),
            done: false,
            due: None,
        });
        if let Some(state) = self.home_dash.as_ref() {
            state.todo_input.update(cx, |input, cx| input.clear(cx));
        }
        self.persist_todos(todos, cx);
    }

    fn dashboard_toggle_todo(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_ref() else { return };
        if state.saving {
            return;
        }
        let Fetch::Ready(data) = &state.settings else { return };
        let todos: Vec<DashboardTodo> = data
            .todos
            .iter()
            .map(|todo| {
                if todo.id == id {
                    DashboardTodo {
                        done: !todo.done,
                        ..todo.clone()
                    }
                } else {
                    todo.clone()
                }
            })
            .collect();
        self.persist_todos(todos, cx);
    }

    fn dashboard_remove_todo(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_ref() else { return };
        if state.saving {
            return;
        }
        let Fetch::Ready(data) = &state.settings else { return };
        let todos: Vec<DashboardTodo> = data.todos.iter().filter(|todo| todo.id != id).cloned().collect();
        self.persist_todos(todos, cx);
    }

    /// Debounced note persistence: acknowledge only the submitted text, keeping later edits dirty.
    pub(crate) fn dashboard_save_note(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_mut() else { return };
        if !state.note_dirty || state.note_saving {
            return;
        }
        state.note_saving = true;
        let notes = state
            .note_input
            .read(cx)
            .text()
            .chars()
            .take(MAX_NOTE_LENGTH)
            .collect::<String>();
        let saved = notes.clone();
        let page = state.todo_input.entity_id();
        self.dashboard_request(
            move |api| api.save_dashboard(&serde_json::json!({ "notes": notes })),
            move |this, result, cx| {
                let mut again = false;
                if let Some(state) = this.home_dash.as_mut().filter(|s| s.todo_input.entity_id() == page) {
                    state.note_saving = false;
                    if result.is_ok() {
                        state.note_saved = saved.clone();
                        state.note_synced = true;
                        if let Fetch::Ready(data) = &mut state.settings {
                            data.notes = saved;
                        }
                        state.note_dirty = state.note_input.read(cx).text() != state.note_saved;
                        again = state.note_dirty;
                    } else {
                        state.note_dirty = true;
                        state.note_failed = true;
                    }
                }
                if again {
                    this.dashboard_save_note(cx);
                }
                cx.notify();
            },
            cx,
        );
    }

    // ---- rendering ----

    /// The whole dashboard page content region (fills the space right of the home sidebar).
    pub fn dashboard_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let available_board = f32::from(window.viewport_size().width)
            - self.panel_width(f32::from(window.viewport_size().width), self.nav_vertical(), false);
        let board = self.dashboard_workspace(window, cx);
        let controls = self.dashboard_workspace_controls(cx);
        let empty = self.dashboard_is_empty();
        let scroll = self
            .home_dash
            .as_ref()
            .map(|state| state.scroll.clone())
            .unwrap_or_default();
        let column = div()
            .id("dashboard-scroll")
            .debug_selector(|| "dashboard-page".into())
            .absolute()
            .inset_0()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .flex()
            .flex_col()
            .child(
                div()
                    .w_full()
                    .flex_none()
                    // The invitation takes the height that is left.
                    .when(empty, |d| d.min_h_full().flex().flex_col())
                    .px(px(if available_board >= 576.0 {
                        DASHBOARD_SIDE_PADDING
                    } else {
                        12.0
                    }))
                    .pt(px(12.0))
                    .pb(px(96.0))
                    .min_w_0()
                    .when(self.home_dash.as_ref().is_some_and(|s| s.draft.is_none()), |column| {
                        column.children(self.year_banner(available_board, window, cx))
                    })
                    .child(board),
            );

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .bg(Theme::surface_base())
            .when(empty, |d| d.child(empty::page_light()))
            .child(column)
            // `right-3 @xl:right-5`: 12px, 20px once the board is 576px wide
            .child(
                div()
                    .absolute()
                    .bottom(px(16.0))
                    .right(px(if available_board >= 576.0 { 20.0 } else { 12.0 }))
                    .max_w(gpui::relative(1.0))
                    .child(controls),
            )
            .child(crate::ui::scrollbar::div_scrollbar("dashboard-scrollbar", &scroll))
            .into_any_element()
    }

    /// A card shell: coloured fill, 22px radius, 20px padding, title + right-hand detail, then the
    /// body (Slint `DashboardCard`). `grow` is the flex-grow weight so the two cards share a row by
    /// the Slint ratios (58/42 or 50/50), wrapping to full width on a narrow window.
    fn dashboard_colors(&self, fallback: CardColors) -> CardColors {
        self.home_dash
            .as_ref()
            .and_then(|s| s.rendering_widget.as_ref())
            .map_or(fallback, |w| workspace::palette(w, fallback))
    }
    fn dashboard_card(
        &self,
        colors: CardColors,
        title: SharedString,
        detail: SharedString,
        basis: f32,
        height: f32,
        body: AnyElement,
    ) -> AnyElement {
        self.dashboard_card_with(colors, title, detail, basis, height, body, None)
    }

    /// `action`: what the web puts in the header next to the title (`Widget`'s `action` prop).
    #[allow(clippy::too_many_arguments)]
    fn dashboard_card_with(
        &self,
        mut colors: CardColors,
        title: SharedString,
        detail: SharedString,
        _basis: f32,
        height: f32,
        body: AnyElement,
        action: Option<AnyElement>,
    ) -> AnyElement {
        let widget = self
            .home_dash
            .as_ref()
            .and_then(|state| state.rendering_widget.as_ref());
        if let Some(widget) = widget {
            colors = workspace::palette(widget, colors);
        }
        let height = widget.map_or(height, workspace::card_height);
        let editing = self.home_dash.as_ref().is_some_and(|s| s.draft.is_some() && !s.saving);
        let bare = widget.is_some_and(|w| matches!(w.id.as_str(), "clock" | "weather"));
        let mut frame = div()
            .relative()
            .w_full()
            .min_w_0()
            .flex_none()
            .h(px(height))
            .rounded(px(DASHBOARD_CARD_RADIUS))
            .when(!bare, |d| d.bg(colors.fill))
            .overflow_hidden()
            .flex()
            .flex_col()
            .border_1()
            .border_color(
                widget
                    .filter(|w| w.appearance.as_deref() == Some("outlined"))
                    .map(workspace::accent)
                    .unwrap_or(gpui::rgba(0)),
            );
        if let Some(widget) = widget {
            if bare {
                use chrono::Timelike;
                let state = self.home_dash.as_ref().unwrap();
                let now = state.preview_time.unwrap_or_else(chrono::Local::now);
                let (condition, day) = if widget.id == "weather" {
                    self.home_dash
                        .as_ref()
                        .and_then(|s| s.weather.as_ref())
                        .map(|f| {
                            (
                                serde_json::to_value(&f.condition)
                                    .ok()
                                    .and_then(|v| v.as_str().map(str::to_owned))
                                    .unwrap_or_else(|| "clear".into()),
                                f.day,
                            )
                        })
                        .unwrap_or(("clear".into(), true))
                } else {
                    ("clear".into(), (6..18).contains(&now.hour()))
                };
                let hour = (widget.id == "clock").then(|| now.hour() as f32 + now.minute() as f32 / 60.0);
                let lift = if hour.is_none() && state.weather.is_some() && !state.weather_searching {
                    weather::dock_height(state.rendering_width - 2., height - 2.).max(8.) - 8.
                } else {
                    0.
                };
                let picker = hour.is_none()
                    && (state.weather_place.is_none() || state.weather_searching)
                    && state.weather_choices.is_empty()
                    && state.weather_error.is_none();
                if hour.is_none() && state.weather_loading() {
                    frame = frame.bg(gpui::linear_gradient(
                        160.,
                        gpui::linear_color_stop(gpui::rgb(0x66758c), 0.),
                        gpui::linear_color_stop(gpui::rgb(0x93a1b4), 1.),
                    ));
                } else {
                    frame = frame.child(scene::scene(
                        condition,
                        day,
                        hour,
                        lift,
                        state.scene_start,
                        state.preview_seconds,
                        picker,
                        state.scene_pending.clone(),
                    ));
                }
            }
            if widget.appearance.as_deref() == Some("outlined") {
                frame = frame.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(4.0))
                        .bg(workspace::accent(widget)),
                );
            }
        }
        if !bare {
            frame = frame.child(
                div()
                    .relative()
                    .h(px(if widget.is_some_and(|w| w.density.as_deref() == Some("compact")) {
                        56.0
                    } else {
                        68.0
                    }))
                    .px(px(22.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .when(editing, |row| row.child(div().w(px(24.0)).flex_none()))
                    .children(widget.filter(|_| !editing).map(|w| {
                        let color = if w.appearance.as_deref() == Some("poster") {
                            gpui::rgba(0xffffffb0)
                        } else {
                            workspace::accent(w)
                        };
                        crate::ui::icon(workspace::glyph(&w.id), 21.0, color)
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(15.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(colors.ink)
                            .truncate()
                            .child(title),
                    )
                    // the todos show their progress as a ring, the others the text they were given
                    .when_some(
                        widget
                            .filter(|w| w.id == "todos")
                            .and_then(|_| self.home_dash.as_ref())
                            .and_then(|state| match &state.settings {
                                Fetch::Ready(data) if !data.todos.is_empty() => {
                                    Some((data.todos.iter().filter(|t| t.done).count(), data.todos.len()))
                                }
                                _ => None,
                            }),
                        |row, (done, total)| {
                            row.child(focus::todos_header(
                                done,
                                total,
                                colors.ink,
                                workspace::accent(widget.unwrap()),
                                workspace::tones(widget).overlay,
                            ))
                        },
                    )
                    .when(
                        widget.is_none_or(|w| !matches!(w.id.as_str(), "todos" | "scheduled" | "note")),
                        |row| {
                            row.child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(ink_alpha(colors.ink, 0.65))
                                    .child(detail),
                            )
                        },
                    )
                    .children(action)
                    .children(
                        widget
                            .filter(|w| w.id == "focus")
                            .and_then(|_| self.home_dash.as_ref())
                            .map(|state| {
                                focus::header(
                                    state.focus_sessions,
                                    colors.ink,
                                    workspace::accent(widget.unwrap()),
                                    workspace::tones(widget).overlay,
                                )
                            }),
                    )
                    .when(editing, |row| row.child(div().w(px(28.0)).flex_none())),
            );
        }
        let (horizontal, bottom) = match widget.map(|w| w.id.as_str()) {
            Some("todos" | "quests" | "scheduled" | "links") => (16., 16.),
            Some("note" | "focus") => (20., 16.),
            _ => (20., 20.),
        };
        frame
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .when(!bare, |d| d.px(px(horizontal)).pb(px(bottom)))
                    .child(body),
            )
            .into_any_element()
    }

    /// Todos card: the list (checkbox toggle, × remove) then the add input with a + button.
    fn dashboard_todos_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = self.dashboard_colors(TODOS);
        let ink = colors.ink;
        let tones = workspace::tones(self.home_dash.as_ref().and_then(|s| s.rendering_widget.as_ref()));
        let (todos, ready) = match self.home_dash.as_ref().map(|s| &s.settings) {
            Some(Fetch::Ready(data)) => (data.todos.clone(), true),
            _ => (Vec::new(), false),
        };
        let saving = self.home_dash.as_ref().is_some_and(|s| s.saving || s.draft.is_some());
        let detail = if todos.is_empty() {
            s("")
        } else {
            s(&format!(
                "{} / {}",
                todos.iter().filter(|t| t.done).count(),
                todos.len()
            ))
        };

        // `TodosWidget`: the open ones as cards, then "done (n)" and the finished ones.
        let accent = self
            .home_dash
            .as_ref()
            .and_then(|s| s.rendering_widget.as_ref())
            .map_or(ink, workspace::accent);
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let usable = ready && !saving;
        let make_card =
            |index: usize, todo: &crate::rest::settings_model::DashboardTodo, cx: &mut Context<Self>| -> AnyElement {
                let (id_toggle, id_remove, id_edit) = (todo.id.clone(), todo.id.clone(), todo.id.clone());
                let done = todo.done;
                let group = SharedString::from(format!("dash-todo-group-{}", todo.id));
                let white = |a: f32| Rgba {
                    a,
                    ..gpui::white().into()
                };
                let check = div()
                    .id(SharedString::from(format!("dash-todo-check-{}", todo.id)))
                    .flex_none()
                    .size(px(22.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_2()
                    .border_color(accent)
                    .when(done, |b| b.bg(accent))
                    .when(usable, |b| {
                        b.cursor_pointer()
                            .hover(move |s| if done { s } else { s.bg(Rgba { a: 0.22, ..accent }) })
                    })
                    .when(done, |b| {
                        b.child(crate::ui::icon("icons/lucide-check.svg", 13.0, TODOS.fill))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.dashboard_toggle_todo(id_toggle.clone(), cx)));
                // `dueChip`
                let due = todo.due.as_deref().filter(|due| !due.is_empty()).map(|due| {
                    let overdue = !done && due < today.as_str();
                    let is_today = due == today;
                    let text = if is_today {
                        crate::i18n::tr("dashboard.todoToday").to_owned()
                    } else {
                        short_date(due)
                    };
                    let (background, color, padding) = if done {
                        (gpui::rgba(0), ink_alpha(ink, 0.55), 0.0)
                    } else if overdue {
                        (gpui::rgba(0xf871711f), gpui::rgb(0xf87171), 8.0)
                    } else if is_today {
                        (Rgba { a: 0.22, ..accent }, ink, 8.0)
                    } else {
                        (ink_alpha(ink, 0.1), ink_alpha(ink, 0.8), 8.0)
                    };
                    div()
                        .px(px(padding))
                        .py(px(2.0))
                        .rounded_full()
                        .bg(background)
                        .text_color(color)
                        .text_size(px(11.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .child(s(&text))
                });
                let body = div()
                    .id(SharedString::from(format!("edit-todo-{}", todo.id)))
                    .debug_selector(|| format!("edit-todo-{}", todo.id))
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(5.0))
                    .when(usable, |b| b.cursor_pointer())
                    .on_click(cx.listener(move |this, _, _, cx| this.dashboard_edit_todo(&id_edit, cx)))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(19.0))
                            .text_color(if done { ink_alpha(ink, 0.55) } else { ink })
                            .when(done, |t| t.line_through())
                            .child(s(&todo.title)),
                    )
                    .children(due);
                let action = |id: String, icon_path: &'static str, danger: bool, cx: &mut Context<Self>| {
                    div()
                        .id(SharedString::from(format!("{id}-{icon_path}")))
                        .simple_tooltip(
                            SharedString::from(format!("todo-tip-{id}-{danger}")),
                            crate::i18n::tr(if danger {
                                "dashboard.deleteTodo"
                            } else {
                                "dashboard.editTodo"
                            }),
                        )
                        .size(px(26.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .when(usable, |b| {
                            b.cursor_pointer().hover(move |s| s.bg(ink_alpha(ink, 0.14)))
                        })
                        .child(crate::ui::icon(
                            icon_path,
                            14.0,
                            if danger {
                                gpui::rgb(0xf87171).into()
                            } else {
                                ink_alpha(ink, 0.7)
                            },
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if danger {
                                this.dashboard_remove_todo(id.clone(), cx)
                            } else {
                                this.dashboard_edit_todo(&id, cx)
                            }
                        }))
                };
                div()
                    .group(group.clone())
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(11.0))
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(white(0.16))
                    .bg(card_glass())
                    .hover(move |s| s.border_color(Rgba { a: 0.45, ..accent }))
                    .child(check)
                    .child(body)
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .gap(px(4.0))
                            .opacity(0.0)
                            .group_hover(group, |s| s.opacity(1.0))
                            .child(action(id_remove.clone(), "icons/lucide-pencil.svg", false, cx))
                            .child(action(id_remove, "icons/lucide-trash-2.svg", true, cx)),
                    )
                    .map(|row| card_entry(row, format!("todo-in-{}", todo.id), index as u64 * 40))
            };
        let open_cards: Vec<AnyElement> = todos
            .iter()
            .filter(|todo| !todo.done)
            .enumerate()
            .map(|(i, todo)| make_card(i, todo, cx))
            .collect();
        let done_cards: Vec<AnyElement> = todos
            .iter()
            .filter(|todo| todo.done)
            .enumerate()
            .map(|(i, todo)| make_card(i, todo, cx))
            .collect();
        let done_count = done_cards.len();

        let list: AnyElement = if todos.is_empty() {
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .pb(px(6.))
                .min_h(px(150.))
                .child(art::illustration(
                    "todos",
                    colors,
                    self.home_dash.as_ref().unwrap().rendering_width,
                ))
                .text_size(px(14.0))
                .text_color(tones.secondary)
                .child(
                    div()
                        .max_w(px(224.))
                        .text_center()
                        .line_height(px(22.75))
                        .child(tr("dashboard.todosEmpty")),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children(open_cards)
                .when(done_count > 0, |list| {
                    list.child(
                        div()
                            .mt(px(6.0))
                            .px(px(2.0))
                            .text_size(px(11.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(ink_alpha(ink, 0.6))
                            .child(s(&crate::i18n::format(
                                "dashboard.todoDoneSection",
                                &[("count", &done_count.to_string())],
                            )
                            .to_uppercase())),
                    )
                })
                .children(done_cards)
                .into_any_element()
        };

        let todo_input = self.home_dash.as_ref().map(|s| s.todo_input.clone());
        let enabled = usable
            && todos.len() < MAX_TODOS
            && todo_input
                .as_ref()
                .is_some_and(|input| !input.read(cx).text().trim().is_empty());
        if let Some(input) = &todo_input {
            input.update(cx, |input, _| input.set_colors(ink, tones.muted));
        }
        let focus_input = todo_input.clone();
        let add_row = div()
            .h(px(46.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.0))
            .pl(px(16.0))
            .pr(px(4.0))
            .py(px(4.0))
            .rounded_full()
            .border_1()
            .border_color(tones.border)
            .when_some(focus_input, |d, input| {
                d.on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    input.read(cx).focus(window)
                })
            })
            .children(todo_input.map(|input| {
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.0))
                    .text_color(ink)
                    .child(input)
            }))
            .child(
                div()
                    .id("dash-todo-add")
                    .flex_none()
                    .size(px(34.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(accent)
                    .when(enabled, |b| b.cursor_pointer())
                    .when(!enabled, |b| b.opacity(0.4))
                    .child(crate::ui::icon("icons/lucide-plus.svg", 16.0, colors.fill))
                    .simple_tooltip("dash-todo-add-tip", crate::i18n::tr("dashboard.addTodo"))
                    .on_click(cx.listener(|this, _, _, cx| this.dashboard_add_todo(cx))),
            );

        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .id("dash-todo-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(list),
            )
            .child(add_row)
            .into_any_element();

        self.dashboard_card(TODOS, tr("dashboard.widgets.todos.title"), detail, 0.58, 280.0, body)
    }

    /// Quick Access card: recent chats (React `QuickAccessWidget`, the first ~6 DMs); click opens
    /// the conversation.
    fn dashboard_avatar(
        &mut self,
        url: Option<&str>,
        name: &str,
        size: f32,
        font: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(url) = url.filter(|url| !url.is_empty()) {
            return self.avatar(Some(url), name, size, font, cx);
        }
        let widget = self.home_dash.as_ref().and_then(|s| s.rendering_widget.as_ref());
        let colors = self.dashboard_colors(QUICK);
        div()
            .size(px(size))
            .flex_none()
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(workspace::tones(widget).overlay)
            .text_color(colors.ink)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(font))
            .line_height(px(font * 1.4))
            .child(name.chars().take(2).collect::<String>())
            .into_any_element()
    }

    fn dashboard_quick_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = self.dashboard_colors(QUICK);
        let mut rows = self
            .data()
            .map(|d| d.dms.iter().cloned().enumerate().collect::<Vec<_>>())
            .unwrap_or_default();
        let pinned = rows
            .iter()
            .any(|(_, dm)| dm.pinned_at.as_deref().is_some_and(|s| !s.is_empty()));
        if pinned {
            rows.retain(|(_, dm)| dm.pinned_at.as_deref().is_some_and(|s| !s.is_empty()));
        }
        rows.truncate(5);
        let widget = self.home_dash.as_ref().and_then(|s| s.rendering_widget.clone());
        let tones = workspace::tones(widget.as_ref());
        let poster = widget
            .as_ref()
            .is_some_and(|w| w.appearance.as_deref() == Some("poster"));
        let inner = self.home_dash.as_ref().map_or(0.0, |s| s.rendering_width) - 40.0;
        let mut body = div()
            .id("dashboard-quick-chats")
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .text_color(colors.ink);
        if rows.is_empty() {
            // `emptyRow`: the drawing, the sentence and a "Arkadaşlar" link side by side
            body = body
                .flex()
                .items_center()
                .justify_center()
                .gap(px(22.0))
                .pt(px(12.0))
                .px(px(6.0))
                .pb(px(24.0))
                .child(art::quick_drawing(colors, tones))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(10.0))
                        .child(
                            div()
                                .max_w(px(208.0))
                                .text_size(px(14.0))
                                .line_height(px(22.75))
                                .text_color(tones.secondary)
                                .child(tr("dashboard.quickAccessEmpty")),
                        )
                        .child(
                            div()
                                .id("dashboard-quick-friends")
                                .h(px(32.0))
                                .px(px(12.0))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .rounded(px(9.0))
                                .border_1()
                                .border_color(tones.border)
                                .bg(tones.overlay)
                                .text_size(px(12.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors.ink)
                                .cursor_pointer()
                                .child(tr("nav.friends"))
                                .on_click(cx.listener(|this, _, _, cx| this.select_by_user(None, cx))),
                        ),
                );
        } else {
            body = body.child(
                div()
                    .pb(px(12.0))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(tones.muted)
                    .child(tr(if pinned {
                        "dashboard.pinnedChats"
                    } else {
                        "dashboard.recentChats"
                    })),
            );
            // `quickList`: auto-fill columns of at least 80px, 12px between rows and 8px between columns
            let columns = (((inner + 8.0) / 88.0).floor() as u16).max(1);
            let mut grid = div().w_full().grid().grid_cols(columns).gap_x(px(8.0)).gap_y(px(12.0));
            for (index, dm) in rows {
                let name = if dm.is_group {
                    dm.name
                        .clone()
                        .unwrap_or_else(|| crate::i18n::tr("sidebar.groupChat").into())
                } else {
                    dm.participant
                        .as_ref()
                        .map(|p| {
                            if p.display_name.is_empty() {
                                p.username.clone()
                            } else {
                                p.display_name.clone()
                            }
                        })
                        .unwrap_or_else(|| crate::i18n::tr("nav.friends").into())
                };
                let avatar = if dm.is_group {
                    dm.icon.as_deref()
                } else {
                    dm.participant.as_ref().and_then(|p| p.avatar_url.as_deref())
                };
                let face = self.dashboard_avatar(avatar, &name, 48.0, 14.0, cx);
                grid = grid.child(
                    div()
                        .id(("dashboard-chat", index))
                        .w_full()
                        .min_w_0()
                        .px(px(8.0))
                        .pt(px(16.0))
                        .pb(px(12.0))
                        .rounded(px(15.0))
                        .bg(gpui::rgba(0xffffff16))
                        .hover(move |s| {
                            s.bg(if poster {
                                gpui::rgba(0xffffff20)
                            } else {
                                gpui::rgba(0xffffff65)
                            })
                        })
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.0))
                        .cursor_pointer()
                        // `ring-4 ring-white/20`
                        .child(
                            div()
                                .relative()
                                .size(px(48.0))
                                .child(
                                    div()
                                        .absolute()
                                        .top(px(-4.0))
                                        .left(px(-4.0))
                                        .size(px(56.0))
                                        .rounded_full()
                                        .border_4()
                                        .border_color(gpui::rgba(0xffffff33)),
                                )
                                .child(face),
                        )
                        .child(
                            div()
                                .w_full()
                                .truncate()
                                .text_center()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .font_weight(FontWeight::MEDIUM)
                                .child(name),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.open_dm(index, cx))),
                );
            }
            body = body.child(grid);
        }
        self.dashboard_card(
            colors,
            tr("dashboard.widgets.quickAccess.title"),
            s(""),
            1.0,
            370.0,
            body.into_any_element(),
        )
    }

    /// During layout editing the note is a read-only preview.
    fn dashboard_note_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = self.dashboard_colors(NOTE);
        let state = self.home_dash.as_ref().unwrap();
        let input = state.note_input.clone();
        let muted = workspace::tones(state.rendering_widget.as_ref()).muted;
        input.update(cx, |input, _| input.set_colors(colors.ink, ink_alpha(muted, 0.70)));
        // `NoteWidget`: the status line sits under the text, right-aligned, not in the header.
        let status = if state.note_saving {
            tr("dashboard.note.saving")
        } else if state.note_failed {
            tr("dashboard.saveFailed")
        } else if !state.note_dirty && state.note_synced {
            tr("dashboard.note.saved")
        } else {
            s("")
        };
        let body = div()
            .h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px(px(2.0))
                    .py(px(4.0))
                    .text_size(px(17.0))
                    .line_height(px(32.0))
                    .when(state.draft.is_some(), |d| {
                        d.opacity(0.6)
                            .overflow_hidden()
                            .text_color(colors.ink)
                            .child(input.read(cx).text().to_owned())
                    })
                    .when(state.draft.is_none(), |d| d.child(input)),
            )
            .child(
                div()
                    .mt(px(8.0))
                    .h(px(16.0))
                    .flex()
                    .justify_end()
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .text_color(muted)
                    .child(status),
            );
        self.dashboard_card(
            colors,
            tr("dashboard.widgets.note.title"),
            s(""),
            1.0,
            370.0,
            body.into_any_element(),
        )
    }

    /// `ScheduledWidget` + `ScheduledHeaderAction`: the pending count and "Mesaj planla" in the header, the job cards below.
    fn dashboard_scheduled_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = self.dashboard_colors(SCHED);
        let widget = self.home_dash.as_ref().and_then(|s| s.rendering_widget.clone());
        let tones = workspace::tones(widget.as_ref());
        let accent = widget.as_ref().map_or(colors.ink, workspace::accent);
        let (loading, failed, items) = match self.home_dash.as_ref().map(|s| &s.scheduled) {
            Some(Fetch::Ready(data)) => (false, false, data.items.clone()),
            Some(Fetch::Failed(_)) => (false, true, Vec::new()),
            _ => (true, false, Vec::new()),
        };
        let error = failed || self.home_dash.as_ref().is_some_and(|s| s.scheduled_error);
        let editing = self.home_dash.as_ref().is_some_and(|s| s.draft.is_some());
        let pending = items
            .iter()
            .filter(|j| {
                matches!(
                    j.status,
                    ScheduledMessageStatus::Pending | ScheduledMessageStatus::Sending
                )
            })
            .count();
        let link = |id: &'static str, disabled: bool| {
            div()
                .id(id)
                .debug_selector(|| id.to_owned())
                .h(px(32.0))
                .px(px(12.0))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .rounded(px(9.0))
                .border_1()
                .border_color(tones.border)
                .bg(tones.overlay)
                .text_size(px(12.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.ink)
                .when(disabled, |d| d.opacity(0.4))
                .when(!disabled, |d| d.cursor_pointer())
                .child(crate::ui::icon("icons/lucide-plus.svg", 16.0, colors.ink))
                .child(tr("dashboard.scheduleMessage"))
        };
        let header = (!items.is_empty()).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .when(pending > 0, |row| {
                    row.child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .px(px(10.0))
                            .py(px(5.0))
                            .rounded_full()
                            .bg(tones.overlay)
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors.ink)
                            .child(crate::ui::icon("icons/lucide-clock.svg", 14.0, colors.ink))
                            .child(SharedString::from(pending.to_string())),
                    )
                })
                .child(link("dashboard-schedule-header", editing).when(!editing, |d| {
                    d.on_click(cx.listener(|this, _, _, cx| this.dashboard_schedule(None, cx)))
                }))
                .into_any_element()
        });
        let mut body = div()
            .id("dashboard-scheduled-list")
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .text_color(colors.ink);
        if error {
            body = body.child(
                div()
                    .mb(px(12.0))
                    .flex()
                    .gap(px(4.0))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(tones.muted)
                    .child(tr("dashboard.scheduleLoadFailed"))
                    .child(
                        div()
                            .id("dashboard-schedule-retry")
                            .cursor_pointer()
                            .underline()
                            .child(tr("dashboard.retry"))
                            .on_click(cx.listener(|this, _, _, cx| this.load_home_dash(cx))),
                    ),
            );
        }
        if loading {
            // `schedSkeleton`
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .children((0..3).map(|_| div().h(px(78.0)).rounded(px(18.0)).bg(gpui::rgba(0xffffff18)))),
            );
        } else if items.is_empty() && !error {
            body = body.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(14.0))
                    .pb(px(8.0))
                    .child(art::illustration(
                        "scheduled",
                        colors,
                        self.home_dash.as_ref().unwrap().rendering_width,
                    ))
                    .child(
                        div()
                            .max_w(px(240.0))
                            .text_center()
                            .text_size(px(14.0))
                            .line_height(px(22.75))
                            .text_color(tones.secondary)
                            .child(tr("dashboard.scheduleEmpty")),
                    )
                    .child(link("dashboard-schedule-empty", editing).when(!editing, |d| {
                        d.on_click(cx.listener(|this, _, _, cx| this.dashboard_schedule(None, cx)))
                    })),
            );
        }
        let mut list = div().flex().flex_col().gap(px(10.0));
        for (index, job) in items.iter().enumerate() {
            let name = self.dashboard_channel_name(&job.channel_id);
            let (edit, cancel) = (job.clone(), job.id.clone());
            let group = SharedString::from(format!("sched-group-{}", job.id));
            let (chip_bg, chip_ink) = match job.status {
                ScheduledMessageStatus::Sent => (gpui::rgba(0x34d3991f), gpui::rgb(0x34d399)),
                ScheduledMessageStatus::Failed => (gpui::rgba(0xf871711f), gpui::rgb(0xf87171)),
                _ => (ink_alpha(accent, 0.2), colors.ink),
            };
            let status_icon = match job.status {
                ScheduledMessageStatus::Sent => "icons/lucide-check.svg",
                ScheduledMessageStatus::Failed => "icons/lucide-triangle-alert.svg",
                _ => "icons/lucide-clock.svg",
            };
            let can_edit = job.status == ScheduledMessageStatus::Pending;
            let can_cancel = matches!(
                job.status,
                ScheduledMessageStatus::Pending | ScheduledMessageStatus::Failed
            );
            let when = chrono::DateTime::parse_from_rfc3339(&job.scheduled_at)
                .ok()
                .map(|time| time.with_timezone(&chrono::Local));
            let (day, month, time) = when.map_or((String::new(), String::new(), job.scheduled_at.clone()), |when| {
                use chrono::{Datelike, Timelike};
                (
                    when.day().to_string(),
                    short_month(when.month0() as usize),
                    format!(
                        "{} {:02}:{:02}",
                        short_weekday(when.weekday()),
                        when.hour(),
                        when.minute()
                    ),
                )
            });
            let action = |id: &'static str, icon: &'static str, danger: bool| {
                div()
                    .id(SharedString::from(format!("{id}-{}", job.id)))
                    .size(px(26.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(tones.border)
                    .bg(Theme::surface_raised())
                    .when(editing, |d| d.opacity(0.5))
                    .when(!editing, |d| {
                        d.cursor_pointer().hover(move |s| {
                            let s = s.bg(Theme::interactive_hover());
                            if danger { s.text_color(gpui::rgb(0xf87171)) } else { s }
                        })
                    })
                    .child(crate::ui::icon(icon, 14.0, tones.secondary))
            };
            list = list.child(
                div()
                    .id(SharedString::from(format!("scheduled-{}", job.id)))
                    .group(group.clone())
                    .relative()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .p(px(12.0))
                    .rounded(px(18.0))
                    .border_1()
                    .border_color(if job.status == ScheduledMessageStatus::Failed {
                        gpui::rgba(0xf8717166)
                    } else {
                        gpui::rgba(0xffffff2a)
                    })
                    .bg(gpui::linear_gradient(
                        145.0,
                        gpui::linear_color_stop(gpui::rgba(0xffffff30), 0.0),
                        gpui::linear_color_stop(gpui::rgba(0xffffff12), 1.0),
                    ))
                    .hover(move |s| s.border_color(ink_alpha(accent, 0.45)))
                    .child(
                        div()
                            .flex_none()
                            .w(px(48.0))
                            .h(px(57.0))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(2.0))
                            .rounded(px(10.0))
                            .border_1()
                            .border_color(ink_alpha(accent, 0.3))
                            .bg(ink_alpha(accent, 0.2))
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .line_height(px(22.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors.ink)
                                    .child(day),
                            )
                            .child(
                                div()
                                    .text_size(px(10.0))
                                    .line_height(px(15.0))
                                    .text_color(tones.muted)
                                    .child(month),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(13.0))
                                            .line_height(px(20.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(colors.ink)
                                            .child(name),
                                    )
                                    // the actions take the chip's place while the card is hovered
                                    .child(
                                        div()
                                            .flex_none()
                                            .flex()
                                            .items_center()
                                            .gap(px(4.0))
                                            .px(px(8.0))
                                            .py(px(2.0))
                                            .rounded_full()
                                            .bg(chip_bg)
                                            .text_size(px(10.0))
                                            .line_height(px(16.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(chip_ink)
                                            .when(can_edit || can_cancel, |d| {
                                                d.group_hover(group.clone(), |s| s.invisible())
                                            })
                                            .child(crate::ui::icon(status_icon, 12.0, chip_ink))
                                            .child(sched_status_label(&job.status)),
                                    ),
                            )
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .max_h(px(36.0))
                                    .overflow_hidden()
                                    .text_size(px(13.0))
                                    .line_height(px(17.875))
                                    .text_color(tones.secondary)
                                    .child(job.content.clone()),
                            )
                            .child(
                                div()
                                    .mt(px(6.0))
                                    .text_size(px(11.0))
                                    .line_height(px(16.5))
                                    .text_color(tones.muted)
                                    .child(time),
                            ),
                    )
                    .when(can_edit || can_cancel, |card| {
                        card.child(
                            div()
                                .absolute()
                                .top(px(8.0))
                                .right(px(8.0))
                                .flex()
                                .gap(px(4.0))
                                .opacity(0.0)
                                .group_hover(group.clone(), |s| s.opacity(1.0))
                                .when(can_edit, |row| {
                                    row.child(
                                        action("sched-edit", "icons/lucide-pencil.svg", false)
                                            .simple_tooltip(
                                                SharedString::from(format!("sched-tip-edit-{}", group)),
                                                crate::i18n::tr("dashboard.editMessage"),
                                            )
                                            .when(!editing, |d| {
                                                d.on_click(cx.listener(move |this, _, _, cx| {
                                                    this.dashboard_schedule(Some(edit.clone()), cx)
                                                }))
                                            }),
                                    )
                                })
                                .when(can_cancel, |row| {
                                    row.child(
                                        action("sched-cancel", "icons/lucide-x.svg", true)
                                            .simple_tooltip(
                                                SharedString::from(format!("sched-tip-cancel-{}", group)),
                                                crate::i18n::tr("dashboard.cancelMessage"),
                                            )
                                            .when(!editing, |d| {
                                                d.on_click(cx.listener(move |this, _, _, cx| {
                                                    this.dashboard_cancel_schedule(cancel.clone(), cx)
                                                }))
                                            }),
                                    )
                                }),
                        )
                    })
                    .map(|row| card_entry(row, format!("scheduled-in-{}", job.id), index as u64 * 45)),
            );
        }
        body = body.child(list);
        self.dashboard_card_with(
            colors,
            tr("dashboard.widgets.scheduled.title"),
            s(""),
            1.0,
            370.0,
            body.into_any_element(),
            header,
        )
    }
}

impl HomeView {
    /// `name` of ScheduledWidget: a DM's person or group, a channel as `# name`, else "Kanal #id".
    fn dashboard_channel_name(&self, channel: &str) -> String {
        if let Some(dm) = self
            .data()
            .and_then(|d| d.dms.iter().find(|dm| dm.channel_id == channel))
        {
            if dm.is_group {
                return dm
                    .name
                    .clone()
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| crate::i18n::tr("sidebar.groupChat").into());
            }
            return dm
                .participant
                .as_ref()
                .map(|p| {
                    if p.display_name.is_empty() {
                        p.username.clone()
                    } else {
                        p.display_name.clone()
                    }
                })
                .unwrap_or_else(|| channel.to_owned());
        }
        let found = self.data().and_then(|d| {
            d.guilds.iter().find_map(|g| {
                self.known_channels(&g.id).and_then(|groups| {
                    groups
                        .into_iter()
                        .flat_map(|g| g.channels)
                        .find(|c| c.id == channel)
                        .map(|c| format!("# {}", c.name))
                })
            })
        });
        found.unwrap_or_else(|| crate::i18n::format("dashboard.channelNumber", &[("id", channel)]))
    }
}

/// The abbreviated month name in the interface language.
fn short_month(month0: usize) -> String {
    crate::dates::label(
        crate::dates::Ymd {
            y: 2024,
            m: (month0 % 12) as u32 + 1,
            d: 1,
        },
        crate::dates::DateStyle::MonthShort,
    )
}

/// The abbreviated weekday name in the interface language.
fn short_weekday(day: chrono::Weekday) -> String {
    crate::dates::weekday_label(day.num_days_from_monday())
}

/// The localized status label for a scheduled message (React `dashboard.status.<status>`).
fn sched_status_label(status: &ScheduledMessageStatus) -> &'static str {
    match status {
        ScheduledMessageStatus::Pending => crate::i18n::tr("dashboard.status.pending"),
        ScheduledMessageStatus::Sending => crate::i18n::tr("dashboard.status.sending"),
        ScheduledMessageStatus::Sent => crate::i18n::tr("dashboard.status.sent"),
        ScheduledMessageStatus::Failed => crate::i18n::tr("dashboard.status.failed"),
        ScheduledMessageStatus::Cancelled => crate::i18n::tr_dynamic("dashboard.status.cancelled"),
        ScheduledMessageStatus::Other => "",
    }
}

/// A stable id for a new todo (React `crypto.randomUUID()`), derived from the system clock. Good
/// enough to key a todo uniquely within one session's adds.
fn gen_todo_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("todo-{nanos:x}")
}
