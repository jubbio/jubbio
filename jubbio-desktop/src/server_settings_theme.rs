//! ThemeSettings.tsx: tier gate, full hue range, semantic palette preview and saved guild overrides.
use crate::{
    home::HomeView,
    rest::stores::guild_details_store::GuildThemeConfig,
    theme::{alpha, ColorIntensity, Theme},
    ui::{icon, Button, Slider},
};
use gpui::{div, prelude::*, px, AnyElement, Context, Rgba, SharedString, Window};
use serde_json::{json, Value};

pub struct ThemeState {
    pub hue: i64,
    pub intensity: &'static str,
    pub mode: &'static str,
    pub busy: bool,
    pub previewing: bool,
}
fn hex_hue(hex: &str) -> Option<i64> {
    let hex = hex.trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let rgb = u32::from_str_radix(hex, 16).ok()?;
    let r = ((rgb >> 16) & 255) as f32 / 255.0;
    let g = ((rgb >> 8) & 255) as f32 / 255.0;
    let b = (rgb & 255) as f32 / 255.0;
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    Some(if d == 0.0 {
        0
    } else {
        let h = if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        (h * 60.0).round() as i64
    })
}
/// `theme.hue`: a number, or its text.
fn config_hue(value: &Value) -> Option<i64> {
    value["hue"].as_f64().or_else(|| value["hue"].as_str().and_then(|t| t.trim().parse::<f64>().ok())).map(|h| h.round() as i64)
}
fn from_config(value: &Value) -> ThemeState {
    ThemeState {
        hue: config_hue(value)
            .or_else(|| value["accent_color"].as_str().and_then(hex_hue))
            .unwrap_or(250),
        intensity: if value["intensity"].as_str().or_else(|| value["header_color"].as_str()) == Some("pastel") {
            "pastel"
        } else {
            "vivid"
        },
        mode: if value["mode"].as_str().or_else(|| value["sidebar_color"].as_str()) == Some("light") {
            "light"
        } else {
            "dark"
        },
        busy: false,
        previewing: false,
    }
}
fn hsl(h: i64) -> Rgba {
    let h = h as f32;
    let a = 0.70 * 0.45;
    let f = |n: f32| {
        let k = (n + h / 30.0) % 12.0;
        0.55 - a * (k - 3.0).min((9.0 - k).min(1.0)).max(-1.0)
    };
    Rgba {
        r: f(0.0),
        g: f(8.0),
        b: f(4.0),
        a: 1.0,
    }
}
fn hex(h: i64) -> String {
    let c = hsl(h);
    format!(
        "#{:02x}{:02x}{:02x}",
        (c.r * 255.0).round() as u32,
        (c.g * 255.0).round() as u32,
        (c.b * 255.0).round() as u32
    )
}
fn palette(hue: i64, intensity: &str, mode: &str) -> crate::theme::Palette {
    Theme::preview_palette(
        hue as f32,
        if intensity == "pastel" {
            ColorIntensity::Pastel
        } else {
            ColorIntensity::Vivid
        },
        mode == "light",
    )
}
fn color(value: u32) -> Rgba {
    gpui::rgba(value)
}
impl HomeView {
    /// `guild.theme_config`: the live value of the details store (even an explicit null: removed), else the READY row.
    /// The gateway sends it as a JSON string or an object; an empty one is no theme (`websocketService`).
    fn ss_theme_config(&self, guild: &str) -> Value {
        let raw = self
            .stores
            .guild_details
            .get(guild)
            .and_then(|v| v.get("theme_config"))
            .or_else(|| self.guild_rows.get(guild).and_then(|v| v.get("theme_config")))
            .cloned()
            .unwrap_or(Value::Null);
        let parsed = match raw {
            Value::String(text) => serde_json::from_str(&text).unwrap_or(Value::Null),
            other => other,
        };
        match parsed {
            Value::Object(map) if !map.is_empty() => Value::Object(map),
            _ => Value::Null,
        }
    }
    pub(crate) fn ss_theme_tier(&self, guild: &str) -> bool {
        self.stores
            .guild_fuel
            .get(guild)
            .and_then(|f| crate::wire::uint(&f["boost_tier"]))
            .unwrap_or(0)
            >= 3
    }
    pub(crate) fn ss_theme_ensure(&mut self, _cx: &mut Context<Self>) {
        let Some(guild) = self
            .server_settings
            .as_ref()
            .filter(|s| s.theme.is_none())
            .map(|s| s.guild_id.clone())
        else {
            return;
        };
        let ts = from_config(&self.ss_theme_config(&guild));
        self.server_settings.as_mut().unwrap().theme = Some(ts);
    }
    /// One theme resolution per render. User appearance is restored when leaving the guild.
    pub(crate) fn apply_visible_theme(&self, window: &Window) {
        let preview = self
            .server_settings
            .as_ref()
            .filter(|s| s.active == "theme")
            .and_then(|s| s.theme.as_ref())
            .filter(|t| t.previewing);
        if let Some(ts) = preview {
            crate::theme::apply("custom", Some(ts.hue as f64), ts.mode, ts.intensity, false);
            return;
        }
        if self.settings.is_none() {
            if let crate::navigation::Route::Guild(guild, _) | crate::navigation::Route::GuildOrientation(guild, _) =
                self.active_route()
            {
                let value = self.ss_theme_config(&guild);
                if config_hue(&value).is_some() || value["accent_color"].as_str().and_then(hex_hue).is_some() {
                    // `applyGuildTheme`: without a mode of its own the theme follows the one the user is in
                    let own_mode = value["mode"].as_str().or_else(|| value["sidebar_color"].as_str());
                    let mode = match own_mode {
                        Some("light") => "light",
                        Some("dark" | "dark_v2") => "dark",
                        _ => {
                            let light = match self
                                .data()
                                .and_then(|d| d.me.settings.pointer("/appearance/theme").and_then(|t| t.as_str().map(str::to_owned)))
                                .as_deref()
                            {
                                Some("light") => true,
                                Some("system") => crate::theme::system_is_light(window.appearance()),
                                Some("custom") => {
                                    self.data().and_then(|d| d.me.settings.pointer("/appearance/colorMode").and_then(|m| m.as_str().map(|m| m == "light"))).unwrap_or(false)
                                }
                                _ => false,
                            };
                            if light { "light" } else { "dark" }
                        }
                    };
                    let ts = from_config(&value);
                    crate::theme::apply("custom", Some(ts.hue as f64), mode, ts.intensity, false);
                    return;
                }
            }
        }
        if let Some(data) = self.data() {
            crate::theme::apply_settings(&data.me.settings, crate::theme::system_is_light(window.appearance()));
        }
    }
    fn ss_theme_save(&mut self, remove: bool, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(1 << 5) || !self.ss_theme_tier(&guild) {
            return;
        }
        let Some(ts) = state.theme.as_ref().filter(|t| !t.busy) else {
            return;
        };
        let (hue, intensity, mode) = (ts.hue, ts.intensity, ts.mode);
        let theme = GuildThemeConfig {
            accent_color: Some(hex(hue)),
            sidebar_color: Some(mode.into()),
            header_color: Some(intensity.into()),
            ..Default::default()
        };
        self.server_settings.as_mut().unwrap().theme.as_mut().unwrap().busy = true;
        let target = guild.clone();
        self.run_in_background(
            move |api| {
                if remove {
                    crate::rest::guilds::delete_guild_theme(&api, &target).map(|_| Value::Null)
                } else {
                    crate::rest::guilds::update_guild_theme(&api, &target, &theme).map(|result| {
                        let mut value = serde_json::to_value(result.data.theme_config).unwrap_or(json!({}));
                        value["hue"] = json!(hue);
                        value["intensity"] = json!(intensity);
                        value["mode"] = json!(mode);
                        value
                    })
                }
            },
            move |this, result, cx| {
                let Some(ts) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.theme.as_mut())
                else {
                    return;
                };
                ts.busy = false;
                match result {
                    Ok(value) => {
                        ts.previewing = false;
                        this.stores
                            .guild_details
                            .entry(guild.clone())
                            .or_insert_with(|| json!({}))["theme_config"] = value.clone();
                        if let Some(row) = this.guild_rows.get_mut(&guild) {
                            row["theme_config"] = value;
                        }
                        this.toast(
                            crate::auth::ToastKind::Success,
                            crate::i18n::tr(if remove {
                                "serverSettings.theme.deleted"
                            } else {
                                "serverSettings.theme.saved"
                            }),
                            "",
                            cx,
                        );
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
    pub(crate) fn ss_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use crate::theme::tw;
        use gpui::FontWeight;
        self.ss_theme_ensure(cx);
        let state = self.server_settings.as_ref().unwrap();
        let guild = state.guild_id.clone();
        let ts = state.theme.as_ref().unwrap();
        let (hue, intensity, mode, busy, previewing) = (ts.hue, ts.intensity, ts.mode, ts.busy, ts.previewing);
        let existing = self.ss_theme_config(&guild).is_object();
        let tr = crate::i18n::tr;
        let amber_button = |id: &'static str, label: SharedString| {
            Button::frame(id)
                .h(px(32.0))
                .px(px(12.0))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .rounded(px(10.0))
                .border_1()
                .border_color(alpha(tw::amber_500(), 0.3))
                .bg(alpha(tw::amber_500(), 0.2))
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(tw::amber_200())
                .hover(|s| s.bg(alpha(tw::amber_500(), 0.3)))
                .child(label)
        };
        let gas_tile = div()
            .size(px(32.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.0))
            .bg(alpha(tw::amber_500(), 0.1))
            .child(icon("icons/solar-gas-station-bold-duotone.svg", 16.0, tw::amber_400()));
        if !self.ss_theme_tier(&guild) {
            return div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(24.0))
                .child(
                    crate::ui::SectionHeader::new(tr("serverSettings.theme.title"))
                        .icon("icons/solar-palette-bold-duotone.svg")
                        .description(tr("serverSettings.theme.description"))
                        .element(),
                )
                .child(
                    div()
                        .rounded(px(14.0))
                        .bg(alpha(Theme::surface_raised(), 0.5))
                        .border_1()
                        .border_color(Theme::border_default())
                        .overflow_hidden()
                        .child(
                            div()
                                .px(px(16.0))
                                .py(px(12.0))
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(gas_tile)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(15.0))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(Theme::text_secondary())
                                                .child(tr("serverSettings.theme.tierLocked")),
                                        )
                                        .child(
                                            div()
                                                .mt(px(2.0))
                                                .text_size(px(13.0))
                                                .text_color(Theme::text_tertiary())
                                                .child(tr("serverSettings.theme.tierLockedDesc")),
                                        ),
                                )
                                .child(
                                    amber_button(
                                        "ss-theme-fuel",
                                        crate::i18n::format("serverSettings.general.unlockWithTier", &[("tier", "3")]).into(),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.close_server_settings(cx);
                                        this.open_guild_fuel(guild.clone(), cx);
                                    })),
                                ),
                        ),
                )
                .into_any_element();
        }

        // saved vs working state
        let saved = from_config(&self.ss_theme_config(&guild));
        let dirty = (saved.hue, saved.intensity, saved.mode) != (hue, intensity, mode);
        let can_save = !busy && (dirty || !existing);
        let p = palette(hue, intensity, mode);
        let accent_now = hsl(hue);

        // 1. header: title + the tier pill, a one-line note under it
        let header = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div().flex_1().min_w_0().child(
                            crate::ui::SectionHeader::new(tr("serverSettings.theme.title"))
                                .icon("icons/solar-palette-bold-duotone.svg")
                                .description(tr("serverSettings.theme.description"))
                                .element(),
                        ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .px(px(10.0))
                            .py(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .rounded_full()
                            .bg(alpha(tw::amber_500(), 0.12))
                            .border_1()
                            .border_color(alpha(tw::amber_500(), 0.3))
                            .child(icon("icons/solar-gas-station-bold-duotone.svg", 12.0, tw::amber_400()))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .line_height(px(14.0))
                                    .font(crate::theme::inter(FontWeight::BOLD))
                                    .text_color(tw::amber_400())
                                    .child("TIER 3"),
                            ),
                    ),
            )
            .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("serverSettings.theme.premiumDesc")));

        // 2. the live preview first: the point of the page is to see the result
        let preview_slot = crate::scroll_cull::cull::probe(
            window, cx, &state.content_scroll,
            SharedString::from(format!("ss-theme-preview-{guild}")),
        );
        let preview_card = preview_slot.visible.then(|| div()
            .rounded(px(16.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.5))
            .overflow_hidden()
            .child(
                div()
                    .px(px(16.0))
                    .pt(px(14.0))
                    .pb(px(10.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon("icons/solar-eye-bold-duotone.svg", 16.0, Theme::text_tertiary()))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_secondary())
                                    .child(tr("serverSettings.theme.previewSection")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().size(px(8.0)).rounded_full().bg(accent_now))
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .font_family("Consolas")
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(hex(hue).to_uppercase())),
                            ),
                    ),
            )
            .child(div().px(px(16.0)).pb(px(16.0)).child(preview(p)))
            .child(
                div()
                    .px(px(16.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_color(Theme::border_default())
                    .flex()
                    .gap(px(10.0))
                    .child(
                        div().mt(px(1.0)).flex_none().child(
                            div()
                                .size(px(16.0))
                                .rounded_full()
                                .bg(Theme::accent_subtle())
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(10.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::accent_primary_text())
                                .child("i"),
                        ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.0))
                            .line_height(px(17.0))
                            .text_color(Theme::text_tertiary())
                            .child(tr("serverSettings.theme.contrastInfo")),
                    ),
            ).into_any_element());
        let preview_card = preview_slot.wrap_isolated(preview_card);

        // 3. colour: swatch + code + actions, hue slider, quick picks
        let panel = |icon_path: &'static str, title: SharedString, description: SharedString, body: AnyElement| {
            div()
                .flex_1()
                .min_w(px(280.0))
                .rounded(px(16.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_raised(), 0.5))
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(
                    div()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(icon(icon_path, 16.0, Theme::text_tertiary()))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(Theme::text_secondary())
                                        .child(title),
                                ),
                        )
                        .child(div().mt(px(2.0)).text_size(px(12.0)).text_color(Theme::text_muted()).child(description)),
                )
                .child(body)
        };
        let icon_button = |id: &'static str, path: &'static str, label: SharedString| {
            Button::frame(id)
                .h(px(32.0))
                .px(px(10.0))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(6.0))
                .rounded(px(10.0))
                .bg(Theme::surface_overlay())
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .hover(|s| s.bg(Theme::interactive_active()))
                .child(icon(path, 14.0, Theme::text_secondary()))
                .child(label)
        };
        let rainbow: Vec<Rgba> = (0..=6).map(|i| hsl(i * 60)).collect();
        let hex_text = hex(hue).to_uppercase();
        let copy_text = hex_text.clone();
        let mut quick = div().flex().flex_wrap().gap(px(8.0));
        for i in 0..12i64 {
            let h = i * 30;
            let active = (hue - h).abs() < 15;
            quick = quick.child(
                div()
                    .id(SharedString::from(format!("ss-theme-preset-{h}")))
                    .size(px(28.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(hsl(h))
                    .border_2()
                    .border_color(if active { tw::white() } else { alpha(tw::white(), 0.0) })
                    .cursor_pointer()
                    .hover(|s| s.border_color(alpha(tw::white(), 0.5)))
                    .when(active, |d| d.child(icon("icons/lucide-check.svg", 14.0, tw::white())))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(t) = this.server_settings.as_mut().and_then(|s| s.theme.as_mut()).filter(|t| !t.busy) {
                            t.hue = h;
                            cx.notify();
                        }
                    })),
            );
        }
        let color_body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .size(px(56.0))
                            .flex_none()
                            .rounded(px(14.0))
                            .border_2()
                            .border_color(alpha(tw::white(), 0.2))
                            .bg(accent_now)
                            .shadow(vec![gpui::BoxShadow {
                                color: alpha(accent_now, 0.3).into(),
                                offset: gpui::point(px(0.0), px(4.0)),
                                blur_radius: px(16.0),
                                spread_radius: px(0.0),
                            }]),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(18.0))
                                    .line_height(px(24.0))
                                    .font_family("Consolas")
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(hex_text)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(format!("{hue}°"))),
                            ),
                    )
                    .child(
                        icon_button("ss-theme-copy", "icons/solar-copy-bold-duotone.svg", SharedString::default()).on_click(
                            cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy_text.clone()));
                                this.toast(
                                    crate::auth::ToastKind::Success,
                                    crate::i18n::tr("serverSettings.theme.hexCopied"),
                                    "",
                                    cx,
                                );
                            }),
                        ),
                    )
                    .child(
                        icon_button("ss-theme-random", "icons/solar-shuffle-bold-duotone.svg", tr("serverSettings.theme.randomize").into())
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(t) = this.server_settings.as_mut().and_then(|s| s.theme.as_mut()).filter(|t| !t.busy) {
                                    t.hue = crate::theme::random_hue() as i64;
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .child(
                Slider::new("ss-theme-hue", hue as f32)
                    .range(0.0, 360.0)
                    .step(1.0)
                    .rainbow(rainbow)
                    .disabled(busy)
                    .on_change(cx.listener(|this, value: &f32, _, cx| {
                        if let Some(t) = this.server_settings.as_mut().and_then(|s| s.theme.as_mut()) {
                            t.hue = *value as i64;
                            cx.notify();
                        }
                    })),
            )
            .child(quick)
            .into_any_element();
        let colors = panel(
            "icons/solar-palette-bold-duotone.svg",
            tr("serverSettings.theme.colorSection").into(),
            tr("serverSettings.theme.colorSectionDesc").into(),
            color_body,
        );

        // 4. mode + intensity as two segmented controls
        let segmented = |group: &'static str, items: Vec<(&'static str, &'static str, &'static str)>, active: &'static str, is_mode: bool, cx: &mut Context<Self>| {
            let mut track = div()
                .flex()
                .gap(px(4.0))
                .p(px(4.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(Theme::surface_inset());
            for (value, label_key, path) in items {
                let selected = value == active;
                track = track.child(
                    div()
                        .id(SharedString::from(format!("{group}-{value}")))
                        .flex_1()
                        .min_w_0()
                        .h(px(36.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .rounded(px(9.0))
                        .cursor_pointer()
                        .text_size(px(13.0))
                        .font(crate::theme::inter(if selected { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }))
                        .when(selected, |d| {
                            d.bg(Theme::accent_subtle())
                                .border_1()
                                .border_color(alpha(Theme::accent_primary(), 0.3))
                                .text_color(Theme::accent_primary_text())
                        })
                        .when(!selected, |d| {
                            d.border_1()
                                .border_color(alpha(tw::white(), 0.0))
                                .text_color(Theme::text_tertiary())
                                .hover(|s| s.text_color(Theme::text_secondary()).bg(alpha(Theme::surface_overlay(), 0.5)))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(t) = this.server_settings.as_mut().and_then(|s| s.theme.as_mut()).filter(|t| !t.busy) {
                                if is_mode {
                                    t.mode = if value == "light" { "light" } else { "dark" };
                                } else {
                                    t.intensity = if value == "pastel" { "pastel" } else { "vivid" };
                                }
                                cx.notify();
                            }
                        }))
                        .child(icon(path, 16.0, if selected { Theme::accent_primary_text() } else { Theme::text_tertiary() }))
                        .child(crate::i18n::tr(label_key)),
                );
            }
            track
        };
        let mode_body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .child(segmented(
                        "ss-theme-mode",
                        vec![
                            ("dark", "serverSettings.theme.dark", "icons/solar-moon-bold-duotone.svg"),
                            ("light", "serverSettings.theme.light", "icons/solar-sun-bold-duotone.svg"),
                        ],
                        mode,
                        true,
                        cx,
                    )),
            )
            .child(
                div().child(segmented(
                    "ss-theme-intensity",
                    vec![
                        ("vivid", "serverSettings.theme.vivid", "icons/solar-bolt-bold-duotone.svg"),
                        ("pastel", "serverSettings.theme.pastel", "icons/solar-cloud-bold-duotone.svg"),
                    ],
                    intensity,
                    false,
                    cx,
                )),
            )
            .into_any_element();
        let modes = panel(
            "icons/solar-sun-bold-duotone.svg",
            tr("serverSettings.theme.modeSection").into(),
            tr("serverSettings.theme.modeSectionDesc").into(),
            mode_body,
        );

        // 5. actions
        let action = |id: &'static str| {
            Button::frame(id)
                .h(px(36.0))
                .px(px(16.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .rounded(px(10.0))
                .text_size(px(14.0))
        };
        let mut buttons = div().flex().flex_wrap().items_center().gap(px(8.0));
        buttons = buttons.child(
            if previewing {
                action("ss-theme-preview")
                    .bg(alpha(tw::amber_500(), 0.1))
                    .border_1()
                    .border_color(alpha(tw::amber_500(), 0.3))
                    .text_color(tw::amber_300())
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .hover(|s| s.bg(alpha(tw::amber_500(), 0.2)))
                    .child(icon("icons/solar-eye-bold-duotone.svg", 14.0, tw::amber_300()))
                    .child(tr("serverSettings.theme.stopPreview"))
            } else {
                action("ss-theme-preview")
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .text_color(Theme::text_secondary())
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .hover(|s| s.bg(Theme::interactive_muted()))
                    .child(icon("icons/solar-eye-bold-duotone.svg", 14.0, Theme::text_secondary()))
                    .child(tr("serverSettings.theme.livePreview"))
            }
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(t) = this.server_settings.as_mut().and_then(|s| s.theme.as_mut()) {
                    t.previewing = !t.previewing;
                    cx.notify();
                }
            })),
        );
        if dirty {
            buttons = buttons.child(
                action("ss-theme-reset")
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .text_color(Theme::text_secondary())
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .hover(|s| s.bg(Theme::interactive_muted()))
                    .child(icon("icons/solar-restart-bold-duotone.svg", 14.0, Theme::text_secondary()))
                    .child(crate::i18n::tr("serverSettings.theme.reset"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let Some(guild) = this.server_settings.as_ref().map(|s| s.guild_id.clone()) else { return };
                        let saved = from_config(&this.ss_theme_config(&guild));
                        if let Some(t) = this.server_settings.as_mut().and_then(|s| s.theme.as_mut()).filter(|t| !t.busy) {
                            t.hue = saved.hue;
                            t.intensity = saved.intensity;
                            t.mode = saved.mode;
                            cx.notify();
                        }
                    })),
            );
        }
        if existing {
            let remove = action("ss-theme-remove")
                .bg(alpha(tw::red_500(), 0.1))
                .border_1()
                .border_color(alpha(tw::red_500(), 0.2))
                .text_color(tw::red_400())
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .when(busy, |d| d.opacity(0.5).cursor_not_allowed())
                .when(!busy, |d| d.hover(|s| s.bg(alpha(tw::red_500(), 0.2))))
                .child(icon("icons/lucide-refresh-cw.svg", 14.0, tw::red_400()))
                .child(tr("serverSettings.theme.remove"));
            buttons = buttons.child(if busy {
                remove.into_any_element()
            } else {
                remove.on_click(cx.listener(|this, _, _, cx| this.ss_theme_save(true, cx))).into_any_element()
            });
        }
        let save = action("ss-theme-save")
            .bg(Theme::accent_primary())
            .text_color(Theme::on_accent_button())
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .when(!can_save, |d| d.opacity(0.5).cursor_not_allowed())
            .when(can_save, |d| d.hover(|s| s.bg(Theme::accent_primary_hover())))
            .when(busy, |d| d.child(crate::ui::spinner("ss-theme-save-sp", 14.0, Theme::on_accent_button())))
            .child(tr("serverSettings.theme.save"));
        buttons = buttons.child(if can_save {
            save.on_click(cx.listener(|this, _, _, cx| this.ss_theme_save(false, cx))).into_any_element()
        } else {
            save.into_any_element()
        });
        let action_bar = div()
            .px(px(16.0))
            .py(px(12.0))
            .rounded(px(16.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.5))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(buttons);

        let controls_slot = crate::scroll_cull::cull::probe(
            window, cx, &state.content_scroll,
            SharedString::from(format!("ss-theme-controls-{guild}")),
        );
        let controls = controls_slot.visible.then(|| {
            div().flex().flex_wrap().gap(px(16.0)).child(colors).child(modes).into_any_element()
        });
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(header)
            .child(preview_card)
            .child(controls_slot.wrap_isolated(controls))
            .child(action_bar)
            .into_any_element()
    }
}

/// Paints the miniature from its final width. Its decorative shapes do not participate in layout.
fn preview(p: crate::theme::Palette) -> AnyElement {
    use gpui::{point, size, Bounds};

    let drawing = gpui::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let width = f32::from(bounds.size.width);
            let mut rect = |x: f32, y: f32, w: f32, h: f32, radius: f32, fill: Rgba| {
                let w = w.min(width - x);
                if w <= 0.0 {
                    return;
                }
                let bounds = Bounds::new(bounds.origin + point(px(x), px(y)), size(px(w), px(h)));
                window.paint_quad(gpui::quad(
                    bounds, px(radius), fill, px(0.0), gpui::transparent_black(), Default::default(),
                ));
            };
            let border = color(p.border_default);
            let inset = color(p.surface_inset);
            let raised = color(p.surface_raised);
            let primary = color(p.text_primary);
            let secondary = color(p.text_secondary);
            let muted = color(p.text_tertiary);
            let accent = color(p.accent_primary);
            let subtle = color(p.accent_subtle);
            let overlay = color(p.surface_overlay);
            let strong = color(p.border_strong);
            let active_text = color(p.accent_primary_text);

            rect(0.0, 0.0, width, 24.0, 0.0, overlay);
            rect(0.0, 23.0, width, 1.0, 0.0, border);
            for x in [10.0, 23.0, 36.0] {
                rect(x, 8.0, 7.0, 7.0, 3.5, strong);
            }

            rect(0.0, 24.0, 48.0, 232.0, 0.0, inset);
            rect(10.0, 34.0, 28.0, 28.0, 10.0, accent);
            rect(14.0, 70.0, 20.0, 2.0, 1.0, border);
            for y in [80.0, 116.0] {
                rect(10.0, y, 28.0, 28.0, 14.0, overlay);
            }

            rect(48.0, 24.0, 132.0, 232.0, 0.0, raised);
            rect(179.0, 24.0, 1.0, 232.0, 0.0, border);
            rect(48.0, 55.0, 131.0, 1.0, 0.0, border);
            rect(58.0, 36.0, 56.0, 6.0, 3.0, primary);
            rect(56.0, 64.0, 115.0, 22.0, 6.0, subtle);
            for (index, bar_width) in [44.0, 60.0, 36.0, 52.0].into_iter().enumerate() {
                let y = 72.5 + index as f32 * 24.0;
                let ink = if index == 0 { active_text } else { alpha(muted, 0.6) };
                rect(76.0, y, bar_width, 5.0, 2.5, ink);
            }
            rect(48.0, 222.0, 131.0, 34.0, 0.0, inset);
            rect(48.0, 222.0, 131.0, 1.0, 0.0, border);
            rect(56.0, 230.0, 18.0, 18.0, 9.0, accent);
            rect(80.0, 236.5, 40.0, 5.0, 2.5, secondary);

            let main = (width - 180.0).max(0.0);
            rect(180.0, 24.0, main, 232.0, 0.0, color(p.surface_base));
            rect(180.0, 55.0, main, 1.0, 0.0, border);
            rect(192.0, 36.0, 48.0, 6.0, 3.0, secondary);
            let lines = (main - 60.0).max(0.0);
            let message_ink = alpha(muted, 0.55);
            for (y, name_width, line_proportion, avatar) in [
                (62.0, 48.0_f32, 1.0, overlay),
                (101.0, 36.0, 0.85, accent),
                (139.0, 56.0, 0.6, strong),
            ] {
                if y == 101.0 {
                    rect(186.0, y, main - 12.0, 36.0, 6.0, subtle);
                    rect(186.0, y, 2.0, 36.0, 1.0, accent);
                }
                rect(194.0, y + 6.0, 24.0, 24.0, 12.0, avatar);
                rect(226.0, y + 6.0, name_width.min(lines), 5.0, 2.5, primary);
                rect(226.0, y + 16.0, lines * line_proportion, 5.0, 2.5, message_ink);
            }
            rect(226.0, 88.0, lines * 0.7, 5.0, 2.5, message_ink);
            rect(188.0, 218.0, main - 16.0, 30.0, 8.0, border);
            rect(189.0, 219.0, main - 18.0, 28.0, 7.0, raised);
            rect(199.0, 230.5, (main - 73.0).clamp(0.0, 96.0), 5.0, 2.5, alpha(muted, 0.45));
            if main >= 62.0 {
                rect(width - 53.0, 225.0, 34.0, 16.0, 5.0, accent);
            }
        },
    ).w_full().h(px(256.0));

    div()
        .relative()
        .rounded(px(12.0))
        .border_1()
        .border_color(alpha(crate::theme::tw::white(), 0.1))
        .overflow_hidden()
        .child(drawing)
        .children((0..4).map(|index| {
            div().absolute().left(px(64.0)).top(px(69.5 + index as f32 * 24.0))
                .text_size(px(11.0)).line_height(px(11.0))
                .text_color(color(if index == 0 { p.accent_primary_text } else { p.text_tertiary }))
                .child("#")
        }))
        .child(
            div().absolute().right(px(12.0)).top(px(31.0)).px(px(8.0)).py(px(2.0))
                .rounded(px(4.0)).bg(color(p.accent_subtle))
                .text_size(px(9.0)).line_height(px(11.0))
                .text_color(color(p.accent_primary_text)).child("Label"),
        )
        .into_any_element()
}
