//! WeatherWidget.tsx: picker, readings and the responsive forecast dock.
use super::*;
use crate::{rest::settings_model::DashboardWidget, ui::icon};
use chrono::Datelike;
use gpui::{point, PathBuilder};

const STACKED_EXTRAS_WIDTH: f32 = 435.;
fn extras_line_height(width: f32) -> f32 {
    if width < STACKED_EXTRAS_WIDTH {
        13.
    } else {
        18.
    }
}

pub(super) fn dock_height(width: f32, height: f32) -> f32 {
    let mut rows = Vec::new();
    if width < 400. {
        rows.push(18.);
    }
    if height >= 400. {
        let lines = if width < STACKED_EXTRAS_WIDTH { 2. } else { 1. };
        rows.push(lines * extras_line_height(width) + 9.);
    }
    if height >= 330. {
        rows.push(if height >= 450. && width >= 480. { 131. } else { 64. });
    }
    if height >= 450. && width < 480. {
        rows.push(132.);
    }
    if rows.is_empty() {
        0.
    } else {
        20. + rows.iter().sum::<f32>() + (rows.len() - 1) as f32 * 10.
    }
}

fn locate_icon() -> impl IntoElement {
    gpui::canvas(
        |_, _, _| (),
        |bounds, _, window, _| {
            let center = bounds.center();
            let mut pen = PathBuilder::stroke(px(1.35));
            for (x, y) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] {
                pen.move_to(center + point(px(x * 5.3), px(y * 5.3)));
                pen.line_to(center + point(px(x * 7.5), px(y * 7.5)));
            }
            for radius in [2.1, 5.35] {
                for i in 0..=32 {
                    let (sin, cos) = (i as f32 * std::f32::consts::TAU / 32.).sin_cos();
                    let p = center + point(px(radius * cos), px(radius * sin));
                    if i == 0 {
                        pen.move_to(p)
                    } else {
                        pen.line_to(p)
                    }
                }
            }
            if let Ok(path) = pen.build() {
                window.paint_path(path, gpui::white());
            }
        },
    )
    .size(px(16.))
}

fn degrees(n: Option<f64>) -> String {
    n.map_or_else(|| "—".into(), |n| format!("{:.0}°", n.round()))
}

fn symbol(condition: &str, day: bool) -> &'static str {
    match (condition, day) {
        ("clear", true) => "icons/solar-sun-2-bold-duotone.svg",
        ("clear", false) => "icons/solar-moon-bold-duotone.svg",
        ("partly", _) => "icons/solar-cloud-sun-bold-duotone.svg",
        ("fog", _) => "icons/solar-waterdrops-bold-duotone.svg",
        ("rain" | "drizzle", _) => "icons/solar-cloud-rain-bold-duotone.svg",
        ("snow" | "freezing", _) => "icons/solar-cloud-snowfall-bold-duotone.svg",
        ("storm", _) => "icons/solar-cloud-bolt-bold-duotone.svg",
        _ => "icons/solar-cloud-bold-duotone.svg",
    }
}

impl DashboardState {
    pub(super) fn weather_loading(&self) -> bool {
        self.weather_place.is_some()
            && self.weather.is_none()
            && self.weather_error.is_none()
            && !self.weather_searching
    }
}

fn skeleton(w: Option<f32>, h: f32, r: f32) -> impl IntoElement {
    div()
        .when_some(w, |d, w| d.w(px(w)))
        .h(px(h))
        .rounded(px(r))
        .overflow_hidden()
        .bg(gpui::rgba(0xffffff22))
        .child(
            gpui::canvas(
                |_, _, _| (),
                |bounds, _, window, _| {
                    thread_local! {static START:std::time::Instant=std::time::Instant::now();}
                    let t = START.with(|start| (start.elapsed().as_secs_f32() / 1.4).fract());
                    let step = bounds.size.width / 32.;
                    for i in 0..32 {
                        let u = ((i as f32 + 0.5) / 64. + t).fract();
                        let opacity = (1. - (u - 0.5).abs() * 4.).max(0.);
                        let b = gpui::Bounds::new(
                            bounds.origin + point(step * i as f32, px(0.)),
                            gpui::size(step, bounds.size.height),
                        );
                        window.paint_quad(gpui::fill(b, ink_alpha(gpui::rgb(0xffffff), opacity * 0.15)));
                    }
                    if !window.image_animations_paused() {
                        window.request_animation_frame();
                    }
                },
            )
            .size_full(),
        )
}

impl HomeView {
    fn weather_locate(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.home_dash.as_mut().filter(|s| !s.weather_busy) else {
            return;
        };
        state.weather_busy = true;
        state.weather_error = None;
        state.weather_search = None;
        state.weather_revision = state.weather_revision.wrapping_add(1);
        let revision = state.weather_revision;
        let page = state.weather_input.entity_id();
        // Windows requires the permission prompt on the foreground UI thread.
        #[cfg(windows)]
        let permission = windows::Devices::Geolocation::Geolocator::RequestAccessAsync();
        let locate = cx.background_spawn(async move {
            #[cfg(windows)]
            {
                use windows::{
                    Devices::Geolocation::{GeolocationAccessStatus, Geolocator},
                    Foundation::TimeSpan,
                };
                let access = permission.ok()?.get().ok()?;
                if access != GeolocationAccessStatus::Allowed {
                    return None;
                }
                let position = Geolocator::new()
                    .ok()?
                    .GetGeopositionAsyncWithAgeAndTimeout(
                        TimeSpan {
                            Duration: 6_000_000_000,
                        },
                        TimeSpan { Duration: 100_000_000 },
                    )
                    .ok()?
                    .get()
                    .ok()?
                    .Coordinate()
                    .ok()?;
                let coords = position.Point().ok()?.Position().ok()?;
                Some((coords.Latitude, coords.Longitude))
            }
            #[cfg(not(windows))]
            None::<(f64, f64)>
        });
        cx.spawn(async move |this, cx| {
            let location = locate.await;
            let _ = this.update(cx, |this, cx| {
                let Some(s) = this
                    .home_dash
                    .as_mut()
                    .filter(|s| s.weather_input.entity_id() == page && s.weather_revision == revision)
                else {
                    return;
                };
                s.weather_busy = false;
                if let Some((lat, lon)) = location {
                    this.dashboard_forecast(
                        extras::Place {
                            name: crate::i18n::tr("dashboard.weather.here").into(),
                            region: None,
                            lat,
                            lon,
                        },
                        cx,
                    );
                } else {
                    s.weather_error = Some("dashboard.weather.error.location");
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn weather_body(&self, widget: &DashboardWidget, cx: &mut Context<Self>) -> AnyElement {
        let state = self.home_dash.as_ref().unwrap();
        let picking = state.weather_searching || state.weather_place.is_none();
        let width = state.rendering_width - 2.;
        let height = workspace::card_height(widget) - 2.;
        let white = gpui::rgb(0xffffff);
        let mut body = div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(10.))
            .pt(px(18.))
            .px(px(20.))
            .pb(px(16.))
            .text_color(white);
        let mut head = div()
            .w_full()
            .min_h_0()
            .flex()
            .justify_between()
            .items_start()
            .gap(px(12.));
        let mut side = div()
            .max_w(gpui::relative(0.52))
            .flex()
            .flex_col()
            .items_end()
            .gap(px(12.));
        if let Some(place) = &state.weather_place {
            side = side.child(
                div()
                    .id("weather-place")
                    .line_height(px(19.5))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded_full()
                    .px(px(11.))
                    .py(px(6.))
                    .bg(gpui::rgba(0xffffff26))
                    .hover(|s| s.bg(gpui::rgba(0xffffff40)))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(icon("icons/lucide-map-pin.svg", 14., white))
                    .child(div().min_w_0().truncate().child(place.name.clone()))
                    .child(icon(
                        if picking {
                            "icons/lucide-x.svg"
                        } else {
                            "icons/lucide-search.svg"
                        },
                        14.,
                        white,
                    ))
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(s) = this.home_dash.as_mut() {
                            s.weather_searching = !s.weather_searching;
                            s.weather_choices.clear();
                            s.weather_error = None;
                            if s.weather_searching {
                                s.weather_input.read(cx).focus(window);
                            }
                        }
                        cx.notify();
                    })),
            );
        }
        if picking {
            head = head.child(div().flex_1()).child(side);
            let input = state.weather_input.clone();
            let bar = div()
                .id("weather-search")
                .debug_selector(|| "weather-search".into())
                .w_full()
                .flex_none()
                .h(px(42.))
                .rounded(px(14.))
                .pl(px(14.))
                .pr(px(6.))
                .flex()
                .items_center()
                .gap(px(8.))
                .bg(gpui::rgba(0x0b152a8c))
                .child(icon("icons/lucide-search.svg", 16., gpui::rgba(0xffffffcc)))
                .child(div().min_w_0().h(px(34.)).flex_1().flex().items_center().child(input))
                .child(
                    div()
                        .id("weather-locate")
                        .size(px(30.))
                        .rounded_full()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .bg(gpui::rgba(0xffffff2e))
                        .hover(|s| s.bg(gpui::rgba(0xffffff4d)))
                        .when(state.weather_busy, |d| {
                            d.child(crate::ui::spinner("weather-locating", 16., gpui::white()))
                        })
                        .when(!state.weather_busy, |d| d.child(locate_icon()))
                        .on_click(cx.listener(|this, _, _, cx| this.weather_locate(cx))),
                );
            body = body.child(head).child(bar);
            if !state.weather_choices.is_empty() {
                body = body.child(
                    div()
                        .id("weather-choices")
                        .min_h_0()
                        .flex_1()
                        .overflow_y_scroll()
                        .rounded(px(14.))
                        .bg(gpui::rgba(0x0b152a99))
                        .p(px(4.))
                        .children(state.weather_choices.iter().cloned().enumerate().map(|(index, place)| {
                            div()
                                .id(("weather-choice", index))
                                .px(px(10.))
                                .py(px(8.))
                                .rounded(px(10.))
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .cursor_pointer()
                                .hover(|d| d.bg(gpui::rgba(0xffffff2e)))
                                .child(icon("icons/lucide-map-pin.svg", 16., white))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .truncate()
                                                .text_size(px(14.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child(place.name.clone()),
                                        )
                                        .children(
                                            place.region.clone().map(|text| {
                                                div().truncate().text_size(px(12.)).opacity(0.75).child(text)
                                            }),
                                        ),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| this.dashboard_forecast(place.clone(), cx)))
                        })),
                );
            }
        } else if state.weather_loading() {
            let reading = div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(skeleton(Some(120.), 64., 14.))
                .child(skeleton(Some(88.), 16., 10.))
                .child(skeleton(Some(64.), 12., 10.));
            body = body.child(head.child(reading).child(side));
            if dock_height(width, height) > 0. {
                body = body.child(
                    div().flex().justify_center().child(
                        div()
                            .w_full()
                            .max_w(px(520.))
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .px(px(14.))
                            .py(px(12.))
                            .rounded(px(18.))
                            .bg(gpui::rgba(0x0b152a33))
                            .child(skeleton(None, 14., 10.))
                            .child(skeleton(None, 46., 12.)),
                    ),
                );
            }
        } else if let Some(f) = &state.weather {
            let name = |c: &crate::rest::components::app::home::dashboard::weather_scene::ItemCondition| {
                serde_json::to_value(c)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default()
            };
            let condition = name(&f.condition);
            let font = (width * 0.21).clamp(54., 92.);
            let readings = div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .relative()
                        .flex()
                        .h(px(font * 0.95))
                        .child(clock_shadow::shadow(degrees(f.temp), font))
                        .text_size(px(font))
                        .line_height(px(font * 0.95))
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::LIGHT)))
                        .children(
                            degrees(f.temp)
                                .chars()
                                .map(|ch| div().flex_none().mr(px(-font * 0.05 - 1.)).child(ch.to_string())),
                        ),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(15.))
                        .line_height(px(22.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(icon(symbol(&condition, f.day), 20., white))
                        .child(crate::i18n::tr_dynamic(&format!(
                            "dashboard.weather.conditions.{condition}"
                        ))),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .line_height(px(18.))
                        .text_size(px(12.))
                        .opacity(0.85)
                        .child(crate::i18n::format(
                            "dashboard.weather.highLow",
                            &[("high", &degrees(f.high)), ("low", &degrees(f.low))],
                        )),
                );
            let stats = [
                ("dashboard.weather.feels", degrees(f.feels)),
                (
                    "dashboard.weather.humidity",
                    f.humidity.map_or("—".into(), |n| format!("{n:.0}%")),
                ),
                (
                    "dashboard.weather.wind",
                    f.wind.map_or("—".into(), |n| format!("{n:.0} km/h")),
                ),
                ("dashboard.weather.rain", format!("{:.0}%", f.rain)),
            ];
            let stat = |(label, value): &(&'static str, String)| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .child(div().opacity(0.75).child(tr(label)))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(value.clone()))
            };
            if width >= 400. {
                side = side.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_end()
                        .gap(px(5.))
                        .children(stats.iter().map(stat)),
                );
            }
            body = body.child(head.child(readings).child(side));
            if dock_height(width, height) > 0. {
                let wide = width >= 480. && height >= 450.;
                let mut dock = div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .w_full()
                    .max_w(px(if wide { 760. } else { 520. }))
                    .debug_selector(|| "weather-dock".into())
                    .rounded(px(18.))
                    .px(px(14.))
                    .py(px(10.))
                    .bg(gpui::rgba(
                        if matches!(condition.as_str(), "snow" | "freezing" | "fog" | "cloudy") {
                            0x0b152a80
                        } else {
                            0x0b152a42
                        },
                    ));
                if width < 400. {
                    dock = dock.child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(12.))
                            .flex_wrap()
                            .whitespace_nowrap()
                            .gap_x(px(8.))
                            .gap_y(px(4.))
                            .line_height(px(18.))
                            .children(
                                stats
                                    .iter()
                                    .zip([
                                        "icons/lucide-thermometer.svg",
                                        "icons/lucide-droplets.svg",
                                        "icons/lucide-wind.svg",
                                        "icons/lucide-umbrella.svg",
                                    ])
                                    .map(|((_, v), id)| {
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(icon(id, 14., gpui::rgba(0xffffffcc)))
                                            .child(v.clone())
                                    }),
                            ),
                    );
                }
                if height >= 400. {
                    let extras = [
                        ("dashboard.weather.uv", format!("{:.1}", f.uv)),
                        ("dashboard.weather.sunrise", f.sunrise.clone().unwrap_or_default()),
                        ("dashboard.weather.sunset", f.sunset.clone().unwrap_or_default()),
                    ];
                    dock = dock.child(
                        div()
                            .flex()
                            .justify_between()
                            .whitespace_nowrap()
                            .pb(px(8.))
                            .border_b_1()
                            .border_color(gpui::rgba(0xffffff2e))
                            .children(
                                extras
                                    .iter()
                                    .zip([
                                        "icons/lucide-sun.svg",
                                        "icons/lucide-sunrise.svg",
                                        "icons/lucide-sunset.svg",
                                    ])
                                    .map(|(item, id)| {
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(5.))
                                            .child(icon(id, 14., gpui::rgba(0xffffffcc)))
                                            .child(
                                                div()
                                                    .flex()
                                                    .gap(px(5.))
                                                    .items_center()
                                                    .text_size(px(12.))
                                                    .line_height(px(extras_line_height(width)))
                                                    .when(width < STACKED_EXTRAS_WIDTH, |d| {
                                                        d.flex_col()
                                                            .items_start()
                                                            .gap(px(0.))
                                                            .text_size(px(if width < 340. { 10. } else { 11. }))
                                                    })
                                                    .child(div().min_w_0().truncate().opacity(0.75).child(tr(item.0)))
                                                    .child(
                                                        div().font_weight(FontWeight::SEMIBOLD).child(item.1.clone()),
                                                    ),
                                            )
                                    }),
                            ),
                    );
                }
                let hours = div()
                    .flex()
                    .when(wide, |d| d.flex_1().min_w_0())
                    .gap(px(4.))
                    .justify_between()
                    .children(f.hours.iter().take(6).map(|h| {
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .flex_1()
                            .min_w_0()
                            .opacity(0.95)
                            .text_size(px(11.))
                            .line_height(px(16.5))
                            .gap(px(4.))
                            .child(h.time.clone())
                            .child(icon(symbol(&name(&h.condition), h.day), 20., white))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .line_height(px(19.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(degrees(h.temp)),
                            )
                    }));
                let days = div().flex().flex_col().when(wide, |d| d.flex_1().min_w_0()).children(
                    f.days.iter().enumerate().map(|(i, day)| {
                        let date = chrono::NaiveDate::parse_from_str(&day.date, "%Y-%m-%d")
                            .map(|d| art::weekday(d.weekday()))
                            .unwrap_or_default();
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .px(px(2.))
                            .h(px(if wide && i == 0 { 32. } else { 33. }))
                            .text_size(px(13.))
                            .when(!wide || i > 0, |d| d.border_t_1())
                            .border_color(gpui::rgba(0xffffff2e))
                            .child(div().child(date))
                            .child(icon(symbol(&name(&day.condition), true), 20., white))
                            .child(div().flex_1())
                            .child(
                                div()
                                    .flex()
                                    .gap(px(4.))
                                    .child(div().font_weight(FontWeight::SEMIBOLD).child(degrees(day.high)))
                                    .child(div().opacity(0.65).child(degrees(day.low))),
                            )
                    }),
                );
                if wide {
                    dock = dock.child(div().flex().items_center().gap(px(22.)).child(hours).child(days));
                } else {
                    if height >= 330. {
                        dock = dock.child(hours);
                    }
                    if height >= 450. {
                        dock = dock.child(days);
                    }
                }
                body = body.child(div().flex().w_full().justify_center().child(dock));
            }
        } else {
            body = body.child(head.child(div().flex_1()).child(side));
        }
        if let Some(key) = state.weather_error {
            body = body.child(
                div()
                    .rounded_full()
                    .px(px(10.))
                    .py(px(4.))
                    .bg(gpui::rgba(0x0b152a8c))
                    .text_size(px(12.))
                    .child(tr(key)),
            );
        }
        body.into_any_element()
    }
}
