use crate::ui::tooltip::SimpleTooltip;
use super::*;
pub(super) use crate::rest::components::app::home::dashboard::weather_widget::Place;
use crate::rest::settings_model::{DashboardLink, DashboardWidget};
use crate::ui::icon;
use chrono::Datelike;
use std::time::{Duration, Instant};

impl HomeView {
    pub(super) fn dashboard_activity_widget(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let colors = self.dashboard_colors(SERVERS);
        let mut activities = std::collections::HashMap::new();
        if let Some(data) = self.data() {
            for (index, guild) in data.guilds.iter().enumerate() {
                let Some(users) = self.stores.voice_states.get(&guild.id) else {
                    continue;
                };
                let Some(groups) = self.known_channels(&guild.id) else {
                    continue;
                };
                for voice in users.values() {
                    let Some(id) = crate::wire::id(&voice["user_id"]).and_then(|id| id.parse::<i64>().ok()) else {
                        continue;
                    };
                    let Some(friend) = data
                        .friends
                        .iter()
                        .find(|f| f.friend_id == id && !f.is_blocked && !f.is_blocked_by)
                    else {
                        continue;
                    };
                    let live = self.stores.presence.get(&id.to_string());
                    let status = live
                        .and_then(|p| p["state"].as_str())
                        .or_else(|| friend.presence.as_ref().map(|p| p.status.as_str()))
                        .unwrap_or("online");
                    if ["offline", "invisible"].contains(&status) || voice["is_bot"] == true {
                        continue;
                    }
                    let Some(channel) = crate::wire::id(&voice["channel_id"]) else {
                        continue;
                    };
                    let Some(row) = groups.iter().flat_map(|g| &g.channels).find(|c| c.id == channel) else {
                        continue;
                    };
                    if guild.is_owner != Some(true)
                        && row.effective_permissions.map_or(row.is_private, |mask| {
                            !crate::permissions::has(mask, crate::permissions::VIEW_CHANNEL)
                        })
                    {
                        continue;
                    }
                    let joined = voice["joined_at"].as_i64().unwrap_or_default();
                    if activities.get(&id).is_some_and(
                        |(old, ..): &(
                            i64,
                            usize,
                            String,
                            String,
                            String,
                            String,
                            Option<String>,
                            bool,
                            bool,
                            usize,
                        )| *old >= joined,
                    ) {
                        continue;
                    }
                    let meta = &friend.friend_metadata;
                    let name = if meta.display_name.is_empty() {
                        meta.username.clone()
                    } else {
                        meta.display_name.clone()
                    };
                    let companions = users
                        .values()
                        .filter(|v| {
                            v["is_bot"] != true
                                && crate::wire::id(&v["channel_id"]).as_ref() == Some(&channel)
                                && crate::wire::id(&v["user_id"]) != Some(id.to_string())
                        })
                        .count();
                    activities.insert(
                        id,
                        (
                            joined,
                            index,
                            channel,
                            row.name.clone(),
                            guild.name.clone(),
                            name,
                            meta.avatar_url.clone(),
                            voice["is_streaming"] == true,
                            friend.is_favorite,
                            companions,
                        ),
                    );
                }
            }
        }
        let mut activities = activities.into_values().collect::<Vec<_>>();
        activities.sort_by(|a, b| b.7.cmp(&a.7).then(b.8.cmp(&a.8)).then(a.5.cmp(&b.5)));
        let mut body = div()
            .id("dashboard-activities")
            .h_full()
            .overflow_y_scroll()
            .flex()
            .flex_wrap()
            .content_start()
            .gap(px(10.0))
            .text_color(colors.ink);
        if activities.is_empty() {
            body = body
                .flex_col()
                .flex_nowrap()
                .items_center()
                .justify_center()
                .child(art::preview("activity", colors.ink))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::MEDIUM)
                        .child(tr("homeActivities.emptyTitle")),
                )
                .child(
                    div()
                        .max_w(px(224.0))
                        .text_center()
                        .text_size(px(12.0))
                        .child(tr("homeActivities.empty")),
                );
        }
        for (_, index, channel, channel_name, guild, name, avatar, streaming, _, companions) in activities {
            let face = self.avatar(avatar.as_deref(), &name, 56.0, 20.0, cx);
            let key = channel.clone();
            body = body.child(
                div()
                    .id(SharedString::from(format!("activity-{index}-{key}-{name}")))
                    .w(px(104.0))
                    .min_w_0()
                    .p(px(8.0))
                    .rounded(px(14.0))
                    .bg(ink_alpha(colors.ink, 0.06))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .child(
                        div().relative().child(face).child(
                            div()
                                .absolute()
                                .bottom(px(-2.0))
                                .right(px(-3.0))
                                .size(px(22.0))
                                .rounded_full()
                                .bg(colors.fill)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(
                                    if streaming {
                                        "icons/solar-screencast-2-bold.svg"
                                    } else {
                                        "icons/solar-headphones-round-bold.svg"
                                    },
                                    12.0,
                                    colors.ink,
                                )),
                        ),
                    )
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_center()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name),
                    )
                    .child(
                        div()
                            .w_full()
                            .rounded_full()
                            .px(px(6.0))
                            .py(px(3.0))
                            .bg(ink_alpha(colors.ink, 0.1))
                            .truncate()
                            .text_size(px(11.0))
                            .child(channel_name),
                    )
                    .child(div().w_full().text_size(px(11.0)).truncate().child(format!(
                        "{guild}{}",
                        if companions > 0 {
                            format!(" · +{companions}")
                        } else {
                            String::new()
                        }
                    )))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_by_user(Some(index), cx);
                        this.open_channel(channel.clone(), cx);
                    })),
            );
        }
        self.dashboard_card(
            SERVERS,
            tr(workspace::title("activity")),
            s(""),
            1.0,
            370.0,
            body.into_any_element(),
        )
    }

    pub(super) fn dashboard_extra_widget(
        &mut self,
        widget: &DashboardWidget,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colors = workspace::palette(widget, TODOS);
        let ink = colors.ink;
        let mut body = div()
            .id(SharedString::from(format!("widget-body-{}", widget.id)))
            .h_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .text_color(ink);
        match widget.id.as_str() {
            "clock" => {
                use chrono::Timelike;
                self.dashboard_tick(cx);
                let now = chrono::Local::now();
                let clock_12h = matches!(self.home_dash.as_ref().map(|s| &s.settings), Some(Fetch::Ready(data)) if data.clock_12h);
                body = body
                    .relative()
                    .p(px(22.0))
                    .text_color(gpui::rgb(0xffffff))
                    .gap(px(4.0))
                    .when(widget.show_clock_face.unwrap_or(true), |d| {
                        d.child(art::clock_face(now.hour(), now.minute()))
                    })
                    .child(
                        div()
                            .text_size(px(57.0))
                            .line_height(px(56.0))
                            .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                            .child(clock_time(now, clock_12h)),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(14.0))
                            .font_weight(FontWeight::MEDIUM)
                            .child(art::weekday(now.weekday())),
                    )
                    .child(div().text_size(px(12.0)).child(clock_date(now)));
            }
            "focus" => {
                let state = self.home_dash.as_mut().unwrap();
                if let Some(end) = state.focus_end {
                    state.focus_remaining =
                        end.saturating_duration_since(Instant::now()).as_millis().div_ceil(1000) as u64;
                    // the end of a round is handled by the ticker (`dashboard_focus_complete`)
                }
                let remaining = state.focus_remaining;
                let mode = state.focus_mode;
                let duration = state.focus_durations[mode];
                let progress = remaining as f32 / (duration * 60) as f32;
                let running = state.focus_end.is_some();
                let mut modes = div().flex().gap(px(4.0));
                for (index, key) in [
                    "dashboard.focus.focus",
                    "dashboard.focus.shortBreak",
                    "dashboard.focus.longBreak",
                ]
                .into_iter()
                .enumerate()
                {
                    modes = modes.child(
                        div()
                            .id(("focus-mode", index))
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded_full()
                            .text_size(px(11.0))
                            .cursor_pointer()
                            .when(state.focus_mode == index, |d| d.bg(ink_alpha(ink, 0.12)))
                            // `disabled={running && timer.mode !== mode}`
                            .when(state.focus_end.is_some() && state.focus_mode != index, |d| d.opacity(0.4))
                            .child(tr(key))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(s) = this.home_dash.as_mut() {
                                    if s.focus_end.is_some() {
                                        return;
                                    }
                                    s.focus_mode = index;
                                    s.focus_end = None;
                                    s.focus_remaining = s.focus_durations[index] * 60;
                                }
                                cx.notify();
                            })),
                    );
                }
                let step = [5_i64, 1, 5][mode];
                let adjust = |direction: i64, path, cx: &mut Context<Self>| {
                    let permitted = (1..=180).contains(&(duration as i64 + direction * step));
                    div()
                        .id(("focus-adjust", usize::from(direction > 0)))
                        .simple_tooltip(
                            format!("focus-adjust-tip-{}", usize::from(direction > 0)),
                            crate::i18n::format(if direction > 0 { "dashboard.focus.more" } else { "dashboard.focus.less" }, &[("count", &step.to_string())]),
                        )
                        .size(px(30.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(ink_alpha(ink, 0.12))
                        .opacity(if permitted { 1.0 } else { 0.4 })
                        .child(icon(path, 15.0, ink))
                        .when(permitted, |d| {
                            d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                let Some(state) = this.home_dash.as_mut() else { return };
                                let current = state.focus_durations[state.focus_mode] as i64;
                                let next = (current + direction * step).clamp(1, 180);
                                let delta = (next - current) * 60;
                                let left = state.focus_remaining.saturating_add_signed(delta);
                                if left == 0 {
                                    return;
                                }
                                state.focus_durations[state.focus_mode] = next as u64;
                                state.focus_remaining = left;
                                super::focus::save(state.focus_durations, state.focus_sessions);
                                if state.focus_end.is_some() {
                                    state.focus_end = Some(Instant::now() + Duration::from_secs(left));
                                }
                                cx.notify();
                            }))
                        })
                };
                body = body
                    .items_center()
                    .child(modes)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(10.0))
                            .child(adjust(-1, "icons/lucide-minus.svg", cx))
                            .child(
                                div()
                                    .relative()
                                    .size(px(if widget.density.as_deref() == Some("compact") {
                                        90.0
                                    } else {
                                        142.0
                                    }))
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .justify_center()
                                    .child(art::focus_ring(progress, workspace::accent(widget)))
                                    .child(div().text_size(px(28.0)).line_height(px(32.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM))).child(format!(
                                        "{:02}:{:02}",
                                        remaining / 60,
                                        remaining % 60
                                    )))
                                    .child(div().text_size(px(11.0)).child(tr([
                                        "dashboard.focus.focus",
                                        "dashboard.focus.shortBreak",
                                        "dashboard.focus.longBreak",
                                    ][mode]))),
                            )
                            .child(adjust(1, "icons/lucide-plus.svg", cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .id("focus-toggle")
                                    .px(px(22.0))
                                    .py(px(10.0))
                                    .rounded_full()
                                    .bg(ink_alpha(ink, 0.14))
                                    .cursor_pointer()
                                    .child(tr(if running {
                                        "dashboard.focus.pause"
                                    } else {
                                        if remaining < duration * 60 {
                                            "dashboard.focus.resume"
                                        } else {
                                            "dashboard.focus.start"
                                        }
                                    }))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(s) = this.home_dash.as_mut() {
                                            s.focus_end = if s.focus_end.is_some() {
                                                None
                                            } else {
                                                Some(Instant::now() + Duration::from_secs(s.focus_remaining.max(1)))
                                            };
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .id("focus-reset")
                                    .simple_tooltip("focus-reset-tip", crate::i18n::tr("dashboard.focus.reset"))
                                    .p(px(10.0))
                                    .cursor_pointer()
                                    .child(icon("icons/lucide-rotate-ccw.svg", 18.0, ink))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(s) = this.home_dash.as_mut() {
                                            s.focus_end = None;
                                            s.focus_remaining = s.focus_durations[s.focus_mode] * 60;
                                        }
                                        cx.notify();
                                    })),
                            ),
                    );
                if running {
                    self.dashboard_tick(cx);
                }
            }
            "links" => {
                let links = self
                    .home_dash
                    .as_ref()
                    .and_then(|s| {
                        if let Fetch::Ready(data) = &s.settings {
                            Some(data.links.clone())
                        } else {
                            None
                        }
                    })
                    .unwrap_or_default();
                body = body.child(self.dashboard_links_body(&links, ink, cx));
            }
            "weather" => {
                let state = self.home_dash.as_ref().unwrap();
                let input = state.weather_input.clone();
                body = body.p(px(18.0)).text_color(gpui::white()).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .rounded(px(8.0))
                                .px(px(10.0))
                                .py(px(6.0))
                                .bg(gpui::rgba(0x08152199))
                                .child(input),
                        )
                        .child(
                            div()
                                .id("weather-search")
                                .cursor_pointer()
                                .rounded(px(8.0))
                                .p(px(8.0))
                                .bg(gpui::rgba(0x08152199))
                                .child(icon("icons/solar-magnifer-bold-duotone.svg", 16.0, gpui::white()))
                                .on_click(cx.listener(|this, _, _, cx| this.dashboard_weather(cx))),
                        ),
                );
                if state.weather_busy {
                    body = body.child(crate::ui::spinner("dashboard-weather-loading", 16.0, gpui::white()));
                }
                if let Some(error) = state.weather_error {
                    body = body.child(div().text_size(px(12.0)).child(tr(error)));
                }
                if !state.weather_choices.is_empty() {
                    let mut choices = div()
                        .id("weather-choices")
                        .flex()
                        .flex_col()
                        .max_h(px(190.0))
                        .overflow_y_scroll()
                        .rounded(px(10.0))
                        .p(px(4.0))
                        .bg(gpui::rgba(0x081521dd));
                    for (index, place) in state.weather_choices.iter().cloned().enumerate() {
                        choices = choices.child(
                            div()
                                .id(("weather-choice", index))
                                .px(px(8.0))
                                .py(px(7.0))
                                .rounded(px(6.0))
                                .cursor_pointer()
                                .hover(|style| style.bg(gpui::rgba(0xffffff25)))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(place.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .child(place.region.clone().unwrap_or_default()),
                                )
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.dashboard_forecast(place.clone(), cx)),
                                ),
                        );
                    }
                    body = body.child(choices);
                } else if let Some(forecast) = &state.weather {
                    let degrees = |value: Option<f64>| value.map_or_else(|| "—".into(), |n| format!("{:.0}°", n));
                    body = body
                        .child(
                            div()
                                .text_size(px(50.0))
                                .line_height(px(48.0))
                                .font(crate::theme::tabular(crate::theme::inter(FontWeight::LIGHT)))
                                .child(degrees(forecast.temp)),
                        )
                        .child(
                            div().text_size(px(13.0)).font_weight(FontWeight::SEMIBOLD).child(
                                state
                                    .weather_place
                                    .as_ref()
                                    .map(|place| place.name.clone())
                                    .unwrap_or_default(),
                            ),
                        )
                        .child(div().text_size(px(12.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL))).child(crate::i18n::format(
                            "dashboard.weather.highLow",
                            &[("high", &degrees(forecast.high)), ("low", &degrees(forecast.low))],
                        )))
                        .child(
                            div()
                                .id("weather-forecast")
                                .min_h_0()
                                .flex_1()
                                .overflow_y_scroll()
                                .rounded(px(10.0))
                                .bg(gpui::rgba(0x08152199))
                                .p(px(10.0))
                                .text_size(px(11.0))
                                .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(8.0))
                                        .child(format!("{} {}", tr("dashboard.weather.feels"), degrees(forecast.feels)))
                                        .child(format!("{} {:.0}%", tr("dashboard.weather.rain"), forecast.rain))
                                        .children(
                                            forecast.wind.map(|wind| {
                                                format!("{} {:.0} km/h", tr("dashboard.weather.wind"), wind)
                                            }),
                                        ),
                                )
                                .child(div().mt(px(6.0)).flex().flex_wrap().gap(px(10.0)).children(
                                    forecast.hours.iter().take(8).map(|hour| {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.0))
                                            .child(hour.time.clone())
                                            .child(degrees(hour.temp))
                                    }),
                                )),
                        );
                } else if !state.weather_busy {
                    body = body.child(div().text_size(px(13.0)).child(tr("dashboard.weather.empty")));
                }
            }
            _ => {}
        }
        let header = if widget.id == "links" { self.dashboard_links_header(ink, cx) } else { None };
        self.dashboard_card_with(colors, tr(workspace::title(&widget.id)), s(""), 1.0, 370.0, body.into_any_element(), header)
    }
    pub(super) fn dashboard_load_extra(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_mut() else { return };
        if state.extra_loading {
            return;
        }
        state.extra_loading = true;
        let generation = self.realtime.generation;
        self.run_in_background(
            |api| {
                let live = crate::rest::creators::get_live_creators(&api).ok();
                let quests = crate::rest::referrals::summary(&api).ok();
                Ok((
                    serde_json::to_value(live).unwrap_or_default(),
                    serde_json::to_value(quests).unwrap_or_default(),
                ))
            },
            move |this, result, cx| {
                if generation != this.realtime.generation {
                    return;
                }
                if let Some(s) = this.home_dash.as_mut() {
                    s.extra_loading = false;
                    match result {
                        Ok((live, quests)) => {
                            s.live_data = live;
                            s.quests_data = quests;
                        }
                        Err(_) => {
                            s.live_data = serde_json::json!({});
                            s.quests_data = serde_json::json!({});
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
    pub(super) fn dashboard_weather(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_mut() else { return };
        let query = state.weather_input.read(cx).text().trim().to_owned();
        if query.is_empty() {
            return;
        }
        state.weather_revision = state.weather_revision.wrapping_add(1);
        state.weather_choices.clear();
        state.weather_error = None;
        state.weather_busy = true;
        let revision = state.weather_revision;
        let account = self.realtime.generation;
        let language = crate::i18n::language();
        self.run_in_background(
            move |api| {
                crate::rest::components::app::home::dashboard::weather_widget::find_place(&api, &query, language)
            },
            move |this, result, cx| {
                if this.realtime.generation != account {
                    return;
                }
                let Some(state) = this
                    .home_dash
                    .as_mut()
                    .filter(|state| state.weather_revision == revision)
                else {
                    return;
                };
                state.weather_busy = false;
                match result {
                    Ok(response) => {
                        state.weather_choices = response
                            .results
                            .into_iter()
                            .take(8)
                            .map(|place| Place {
                                name: place.name,
                                region: place.country,
                                lat: place.latitude,
                                lon: place.longitude,
                            })
                            .collect();
                        if state.weather_choices.is_empty() {
                            state.weather_error = Some("dashboard.weather.noResults");
                        }
                    }
                    Err(_) => state.weather_error = Some("dashboard.weather.error.network"),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn dashboard_forecast(&mut self, place: Place, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_mut() else { return };
        state.weather_revision = state.weather_revision.wrapping_add(1);
        state.weather_busy = true;
        state.weather_choices.clear();
        state.weather_error = None;
        let revision = state.weather_revision;
        let account = self.realtime.generation;
        let target = place.clone();
        self.run_in_background(
            move |api| crate::rest::components::app::home::dashboard::weather_widget::fetch_forecast(&api, &target),
            move |this, result, cx| {
                if this.realtime.generation != account {
                    return;
                }
                let Some(state) = this
                    .home_dash
                    .as_mut()
                    .filter(|state| state.weather_revision == revision)
                else {
                    return;
                };
                state.weather_busy = false;
                match result {
                    Ok(forecast) => {
                        state.weather_place = Some(place);
                        state.weather = Some(forecast);
                    }
                    Err(_) => state.weather_error = Some("dashboard.weather.error.network"),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn dashboard_remove_link(&mut self, id: &str, cx: &mut Context<Self>) {
        let links = self.home_dash.as_ref().and_then(|s| {
            if let Fetch::Ready(data) = &s.settings {
                Some(data.links.iter().filter(|link| link.id != id).cloned().collect())
            } else {
                None
            }
        });
        if let Some(links) = links {
            self.dashboard_persist_links(links, cx);
        }
    }
    pub(super) fn dashboard_persist_links(&mut self, links: Vec<DashboardLink>, cx: &mut Context<Self>) {
        let generation = self.realtime.generation;
        self.run_in_background(
            move |api| {
                crate::rest::settings::update_home_settings(
                    &api,
                    HomeSettingsPatch {
                        dashboard: Some(DashboardSettingsPatch {
                            links: Some(links.clone()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    None,
                )?;
                Ok(links)
            },
            move |this, result, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                if let (Some(s), Ok(links)) = (this.home_dash.as_mut(), result) {
                    if let Fetch::Ready(data) = &mut s.settings {
                        data.links = links;
                    }
                    s.link_dialog = false;
                }
                cx.notify();
            },
            cx,
        );
    }
}

pub(super) fn valid_link(text: &str) -> Option<reqwest::Url> {
    let text = text.trim();
    if text.is_empty() || text.chars().any(char::is_control) {
        return None;
    }
    let url = reqwest::Url::parse(text)
        .or_else(|_| reqwest::Url::parse(&format!("https://{text}")))
        .ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

/// `toLocaleTimeString({ hour: '2-digit', minute: '2-digit', hour12 })`.
fn clock_time(now: chrono::DateTime<chrono::Local>, twelve: bool) -> String {
    use chrono::Timelike;
    if !twelve {
        return format!("{:02}:{:02}", now.hour(), now.minute());
    }
    let (pm, hour) = now.hour12();
    let marker = crate::dates::meridiem(pm);
    format!("{:02}:{:02} {marker}", hour, now.minute())
}

/// `toLocaleDateString({ day: 'numeric', month: 'long', year: 'numeric' })`: "28 Kasım 2026".
fn clock_date(now: chrono::DateTime<chrono::Local>) -> String {
    use chrono::Datelike;
    static CALENDAR: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    let calendar = CALENDAR.get_or_init(|| serde_json::from_str(include_str!("../../assets/dashboard/calendar.json")).unwrap_or_default());
    let month = calendar[crate::i18n::language()]["months"][now.month0() as usize].as_str().unwrap_or("");
    format!("{} {} {}", now.day(), month, now.year())
}
