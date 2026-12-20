use super::*;
pub(super) use crate::rest::components::app::home::dashboard::weather_widget::Place;
use crate::rest::settings_model::{DashboardLink, DashboardWidget};
use crate::ui::icon;
use crate::ui::tooltip::SimpleTooltip;
use chrono::Datelike;
use std::time::{Duration, Instant};

#[derive(serde::Deserialize, serde::Serialize)]
struct SavedWeatherCity {
    #[serde(default)]
    manual: bool,
    #[serde(flatten)]
    place: Place,
}

fn saved_weather_city(data: &[u8]) -> Option<Place> {
    let SavedWeatherCity { manual, place } = serde_json::from_slice(data).ok()?;
    // Legacy device positions had no region. Ask again if the source is ambiguous.
    if !manual && place.region.is_none() {
        return None;
    }
    (place.lat.abs() <= 90.0 && place.lon.abs() <= 180.0).then_some(place)
}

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
        let state = self.home_dash.as_ref().unwrap();
        let widget = state.rendering_widget.as_ref();
        let tones = workspace::tones(widget);
        let accent = widget.map_or(colors.ink, workspace::accent);
        let columns = ((state.rendering_width - 42. + 10.) / 142.).floor().max(1.) as u16;
        if state.preview_activity {
            activities.push((
                0,
                0,
                "demo".into(),
                "Sohbet".into(),
                "Jubbio".into(),
                "Deniz".into(),
                None,
                false,
                false,
                2,
            ));
            activities.push((
                0,
                0,
                "stream".into(),
                "Yayın".into(),
                "Jubbio".into(),
                "Ece".into(),
                None,
                true,
                false,
                1,
            ));
        }
        let mut body = div()
            .id("dashboard-activities")
            .h_full()
            .overflow_y_scroll()
            .when(!activities.is_empty(), |d| d.grid().grid_cols(columns))
            .content_start()
            .gap(px(10.0))
            .text_color(colors.ink);
        if activities.is_empty() {
            body = body
                .flex()
                .flex_col()
                .flex_nowrap()
                .items_center()
                .justify_center()
                .pb(px(18.))
                .child(
                    div().h(px(76.)).mb(px(12.)).flex().gap(px(7.)).items_center().children(
                        [16., 32., 46., 24., 54., 36., 20.]
                            .into_iter()
                            .enumerate()
                            .map(|(i, h)| {
                                div()
                                    .w(px(7.))
                                    .h(px(h))
                                    .rounded(px(6.))
                                    .bg(ink_alpha(accent, if i % 2 == 0 { 0.38 } else { 0.75 }))
                            }),
                    ),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(FontWeight::MEDIUM)
                        .line_height(px(20.))
                        .text_color(tones.secondary)
                        .child(tr("homeActivities.emptyTitle")),
                )
                .child(
                    div()
                        .max_w(px(224.0))
                        .text_center()
                        .text_size(px(12.0))
                        .line_height(px(19.5))
                        .text_color(tones.muted)
                        .child(tr("homeActivities.empty")),
                );
        }
        for (i, (_, index, channel, channel_name, guild, name, avatar, streaming, _, companions)) in
            activities.into_iter().enumerate()
        {
            let badge = if streaming { gpui::rgb(0xac3552) } else { accent };
            let glyph = if streaming { gpui::rgb(0xffffff) } else { colors.fill };
            let face = self.dashboard_avatar(avatar.as_deref(), &name, 56.0, 16.0, cx);
            let key = channel.clone();
            body = body.child(
                div()
                    .id(SharedString::from(format!("activity-{index}-{key}-{name}")))
                    .min_w_0()
                    .px(px(10.))
                    .pt(px(16.))
                    .pb(px(14.))
                    .text_center()
                    .rounded(px(18.))
                    .border_1()
                    .border_color(gpui::rgba(0xffffff2a))
                    .bg(card_glass())
                    .hover(move |d| d.border_color(ink_alpha(accent, 0.55)))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .child(
                        div()
                            .relative()
                            .rounded_full()
                            .mb(px(4.))
                            .border_color(badge)
                            .border(px(3.))
                            .bg(colors.fill)
                            .child(face)
                            .child(
                                div()
                                    .absolute()
                                    .bottom(px(-2.0))
                                    .right(px(-2.0))
                                    .size(px(22.0))
                                    .rounded_full()
                                    .bg(badge)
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
                                        glyph,
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_center()
                            .text_size(px(13.0))
                            .line_height(px(19.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(name),
                    )
                    .child(
                        div()
                            .max_w_full()
                            .rounded_full()
                            .px(px(10.0))
                            .py(px(3.0))
                            .bg(if streaming { badge } else { ink_alpha(accent, 0.2) })
                            .text_color(if streaming { glyph } else { colors.ink })
                            .font_weight(FontWeight::SEMIBOLD)
                            .line_height(px(16.5))
                            .truncate()
                            .text_size(px(11.0))
                            .child(channel_name),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_size(px(11.0))
                            .line_height(px(16.5))
                            .text_color(tones.muted)
                            .truncate()
                            .child(format!(
                                "{guild}{}",
                                if companions > 0 {
                                    format!(" · +{companions}")
                                } else {
                                    String::new()
                                }
                            )),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_by_user(Some(index), cx);
                        this.open_channel(channel.clone(), cx);
                    }))
                    .map(|row| card_entry(row, format!("activity-in-{i}-{key}"), i as u64 * 45)),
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
                let state = self.home_dash.as_ref().unwrap();
                let now = state.preview_time.unwrap_or_else(chrono::Local::now);
                let clock_12h = matches!(&state.settings, Fetch::Ready(data) if data.clock_12h);
                let time = clock_time(now, clock_12h);
                let size = ((state.rendering_width - 2.) * 0.19).clamp(40., 76.);
                // GPUI rounds each tabular glyph up to a whole pixel. Offset the accumulated tracking.
                let digits = || {
                    div()
                        .relative()
                        .left(px(1.))
                        .top(px(1.))
                        .flex()
                        .text_size(px(size))
                        .line_height(px(size * 0.95))
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                        .children(
                            time.chars()
                                .map(|ch| div().flex_none().mr(px(-size * 0.06 - 1.)).child(ch.to_string())),
                        )
                };
                body = body
                    .relative()
                    .px(px(22.))
                    .py(px(20.))
                    .text_color(gpui::white())
                    .gap(px(4.))
                    .when(widget.show_clock_face.unwrap_or(true), |d| {
                        d.child(art::clock_face(now.hour(), now.minute()))
                    })
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .h(px(size * 0.95))
                            .child(clock_shadow::shadow(time.clone(), size))
                            .child(digits()),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(art::weekday(now.weekday())),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .opacity(0.8)
                            .child(clock_date(now)),
                    );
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
                let progress = 1. - remaining as f32 / (duration * 60) as f32;
                let running = state.focus_end.is_some();
                let tones = workspace::tones(Some(widget));
                let accent = workspace::accent(widget);
                let height = workspace::card_height(widget);
                let ring = focus::ring_size(
                    state.rendering_width,
                    height,
                    widget.density.as_deref() == Some("compact"),
                    running,
                );
                let font = ring * if running { 0.22 } else { 0.19 };
                let control = if running { 44. } else { 38. };
                let mut modes = div()
                    .flex_none()
                    .flex()
                    .gap(px(2.))
                    .p(px(3.))
                    .rounded_full()
                    .bg(tones.overlay);
                for (index, key) in [
                    "dashboard.focus.focus",
                    "dashboard.focus.shortBreak",
                    "dashboard.focus.longBreak",
                ]
                .into_iter()
                .enumerate()
                {
                    if running && index != mode {
                        continue;
                    }
                    modes = modes.child(
                        div()
                            .id(("focus-mode", index))
                            .px(px(12.0))
                            .py(px(5.0))
                            .line_height(px(16.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tones.secondary)
                            .rounded_full()
                            .text_size(px(11.0))
                            .cursor_pointer()
                            .when(state.focus_mode == index, |d| d.bg(accent).text_color(colors.fill))
                            // `disabled={running && timer.mode !== mode}`
                            .when(state.focus_end.is_some() && state.focus_mode != index, |d| {
                                d.opacity(0.4)
                            })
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
                            crate::i18n::format(
                                if direction > 0 {
                                    "dashboard.focus.more"
                                } else {
                                    "dashboard.focus.less"
                                },
                                &[("count", &step.to_string())],
                            ),
                        )
                        .size(px(30.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(tones.overlay)
                        .opacity(if permitted { 1.0 } else { 0.4 })
                        .child(icon(path, 16.0, tones.secondary))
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
                    .justify_center()
                    .gap(px((height * 0.03).clamp(6., 16.)))
                    .child(modes)
                    .child(
                        div()
                            .flex_none()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(10.0))
                            .child(adjust(-1, "icons/lucide-minus.svg", cx))
                            .child(
                                div()
                                    .relative()
                                    .size(px(ring))
                                    .gap(px(2.))
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .justify_center()
                                    .child(art::focus_ring(progress, accent, tones.border))
                                    .child(
                                        div()
                                            .text_size(px(font))
                                            .line_height(px(font))
                                            .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                                            .child(format!("{:02}:{:02}", remaining / 60, remaining % 60)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .line_height(px(16.5))
                                            .text_color(if running { accent } else { tones.muted })
                                            .child(
                                                crate::i18n::tr(
                                                    [
                                                        "dashboard.focus.focus",
                                                        "dashboard.focus.shortBreak",
                                                        "dashboard.focus.longBreak",
                                                    ][mode],
                                                )
                                                .to_uppercase(),
                                            ),
                                    ),
                            )
                            .child(adjust(1, "icons/lucide-plus.svg", cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .flex_none()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("focus-toggle")
                                    .px(px(if running { 26. } else { 20. }))
                                    .h(px(control))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .bg(accent)
                                    .text_color(colors.fill)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(13.))
                                    .child(icon(
                                        if running {
                                            "icons/lucide-pause.svg"
                                        } else {
                                            "icons/lucide-play.svg"
                                        },
                                        16.,
                                        colors.fill,
                                    ))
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
                                    .size(px(control))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(tones.overlay)
                                    .cursor_pointer()
                                    .child(icon("icons/lucide-rotate-ccw.svg", 16.0, tones.secondary))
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
                if let Some(state) = self.home_dash.as_mut().filter(|s| !s.weather_started) {
                    state.weather_started = true;
                    let page = state.todo_input.entity_id();
                    cx.spawn(async move |this, cx| {
                        let place = cx
                            .background_spawn(async move {
                                if cfg!(test) {
                                    return None;
                                }
                                let path = crate::platform::prefs_dir()?.join("dashboard-weather.json");
                                saved_weather_city(&std::fs::read(path).ok()?)
                            })
                            .await;
                        if let Some(place) = place {
                            let _ = this.update(cx, |this, cx| {
                                if this
                                    .home_dash
                                    .as_ref()
                                    .is_some_and(|s| s.todo_input.entity_id() == page && s.weather_revision == 0)
                                {
                                    this.dashboard_forecast(place, cx);
                                }
                            });
                        }
                    })
                    .detach();
                }
                return self.dashboard_card(colors, s(""), s(""), 1., 370., self.weather_body(widget, cx));
            }
            _ => {}
        }
        let header = if widget.id == "links" {
            self.dashboard_links_header(ink, cx)
        } else {
            None
        };
        self.dashboard_card_with(
            colors,
            tr(workspace::title(&widget.id)),
            s(""),
            1.0,
            370.0,
            body.into_any_element(),
            header,
        )
    }
    pub(super) fn dashboard_load_extra(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_mut() else { return };
        if state.extra_loading {
            return;
        }
        state.extra_loading = true;
        let page = state.todo_input.entity_id();
        self.dashboard_request(
            |api| {
                let live = crate::rest::creators::get_live_creators(&api).ok();
                let quests = crate::rest::referrals::summary(&api).ok();
                Ok((
                    serde_json::to_value(live).unwrap_or_default(),
                    serde_json::to_value(quests).unwrap_or_default(),
                ))
            },
            move |this, result, cx| {
                if let Some(s) = this.home_dash.as_mut().filter(|s| s.todo_input.entity_id() == page) {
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
        if query.chars().count() < 2 {
            return;
        }
        state.weather_revision = state.weather_revision.wrapping_add(1);
        state.weather_choices.clear();
        state.weather_error = None;
        state.weather_busy = true;
        let revision = state.weather_revision;
        let page = state.todo_input.entity_id();
        let language = crate::i18n::language();
        self.dashboard_request(
            move |api| {
                crate::rest::components::app::home::dashboard::weather_widget::search_places(&api, &query, language)
            },
            move |this, result, cx| {
                let Some(state) = this
                    .home_dash
                    .as_mut()
                    .filter(|state| state.todo_input.entity_id() == page && state.weather_revision == revision)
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

    pub(super) fn dashboard_forecast(&mut self, place: Place, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_mut() else { return };
        state.weather_revision = state.weather_revision.wrapping_add(1);
        state.weather_busy = true;
        state.weather_choices.clear();
        state.weather_error = None;
        let revision = state.weather_revision;
        let page = state.todo_input.entity_id();
        if state.weather_searching || state.weather_place.is_none() {
            state.weather = None;
            state.weather_searching = false;
            state.weather_input.update(cx, |input, cx| {
                input.set_placeholder(crate::i18n::tr("dashboard.weather.search"), cx);
                input.set_text("", cx);
            });
            state.weather_place = Some(place.clone());
        }
        let target = place.clone();
        let refresh = place.clone();
        state.weather_refresh = Some(cx.spawn(async move |this, cx| {
            gpui::Timer::after(std::time::Duration::from_secs(15 * 60)).await;
            let _ = this.update(cx, |this, cx| {
                if this
                    .home_dash
                    .as_ref()
                    .is_some_and(|s| s.weather_choices.is_empty() && !s.weather_searching && !s.weather_busy)
                {
                    this.dashboard_forecast(refresh, cx);
                }
            });
        }));
        self.dashboard_request(
            move |api| crate::rest::components::app::home::dashboard::weather_widget::fetch_forecast(&api, &target),
            move |this, result, cx| {
                let Some(state) = this
                    .home_dash
                    .as_mut()
                    .filter(|state| state.todo_input.entity_id() == page && state.weather_revision == revision)
                else {
                    return;
                };
                state.weather_busy = false;
                match result {
                    Ok(forecast) => {
                        if !cfg!(test) {
                            let saved = SavedWeatherCity { manual: true, place };
                            cx.background_spawn(async move {
                                if let (Some(dir), Ok(data)) =
                                    (crate::platform::prefs_dir(), serde_json::to_vec(&saved))
                                {
                                    let _ = std::fs::create_dir_all(&dir);
                                    let _ = std::fs::write(dir.join("dashboard-weather.json"), data);
                                }
                            })
                            .detach();
                        }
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
        let Some(state) = self.home_dash.as_mut().filter(|s| !s.saving) else {
            return;
        };
        state.saving = true;
        cx.notify();
        self.dashboard_request(
            move |api| {
                api.save_dashboard(&serde_json::json!({ "links": links }))?;
                Ok(links)
            },
            move |this, result, cx| {
                let Some(s) = this.home_dash.as_mut() else { return };
                s.saving = false;
                if let Ok(links) = result {
                    if let Fetch::Ready(data) = &mut s.settings {
                        data.links = links;
                    }
                    s.link_dialog = false;
                } else {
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
}

pub(super) fn valid_link(text: &str) -> Option<reqwest::Url> {
    let text = text.trim();
    if text.is_empty() || text.len() > 2048 || text.chars().any(char::is_control) {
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
    let calendar = CALENDAR
        .get_or_init(|| serde_json::from_str(include_str!("../../assets/dashboard/calendar.json")).unwrap_or_default());
    let month = calendar[crate::i18n::language()]["months"][now.month0() as usize]
        .as_str()
        .unwrap_or("");
    format!("{} {} {}", now.day(), month, now.year())
}

#[test]
fn weather_restores_manual_cities_but_not_legacy_device_coordinates() {
    let device = br#"{"name":"My location","region":null,"lat":40.1,"lon":29.2}"#;
    assert!(saved_weather_city(device).is_none());

    let legacy = br#"{"name":"Bursa","region":"TR","lat":40.2,"lon":29.1}"#;
    let mut place = saved_weather_city(legacy).unwrap();
    assert_eq!(place.name, "Bursa");

    // Some city results do not include a country.
    place.region = None;
    let saved = serde_json::to_vec(&SavedWeatherCity { manual: true, place }).unwrap();
    assert_eq!(saved_weather_city(&saved).unwrap().name, "Bursa");
}
