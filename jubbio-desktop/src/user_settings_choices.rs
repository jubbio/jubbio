//! Appearance choices, language selection and local clock preview.
use super::*;
use crate::ui::{Choice, ChoiceArt, ChoiceGroup, ChoiceStyle};
use gpui::rgb;

fn t(key: &str) -> SharedString {
    SharedString::from(crate::i18n::tr_dynamic(key).to_owned())
}

// Keep the order, native labels and country flags aligned with src/i18n/languages.ts.
const LANGUAGE_OPTIONS: &[(&str, &str, &str)] = &[
    ("tr", "Türkçe", "flags/tr.png"),
    ("en", "English", "flags/en.png"),
    ("az", "Azərbaycan Türkcəsi", "flags/az.png"),
    ("uz", "O'zbekcha", "flags/uz.png"),
    ("es", "Español", "flags/es.png"),
    ("ru", "Русский", "flags/ru.png"),
    ("de", "Deutsch", "flags/de.png"),
    ("nl", "Nederlands", "flags/nl.png"),
    ("el", "Ελληνικά", "flags/el.png"),
    ("pl", "Polski", "flags/pl.png"),
    ("fr", "Français", "flags/fr.png"),
    ("pt", "Português (Brasil)", "flags/pt.png"),
    ("uk", "Українська", "flags/uk.png"),
    ("ar", "العربية", "flags/ar.png"),
];

impl HomeView {
    fn choice_group(
        &self,
        id: &'static str,
        choices: Vec<Choice>,
        selected: String,
        columns: usize,
        apply: impl Fn(&mut Self, &str, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.entity();
        ChoiceGroup::new(id, choices, selected)
            .columns(columns)
            .style(match id {
                "font" => ChoiceStyle::Segmented,
                "theme" | "nav" | "density" => ChoiceStyle::Tiles,
                _ => ChoiceStyle::current(),
            })
            .compact(matches!(id, "nav" | "density"))
            .on_select(move |value, _, cx| {
                let value = value.to_owned();
                view.update(cx, |this, cx| {
                    apply(this, &value, cx);
                    this.settings_recompute_dirty();
                    cx.notify();
                });
            })
            .into_any_element()
    }

    pub(super) fn theme_group(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.settings.as_ref().unwrap().appearance.theme.clone();
        let dark_v2 = [rgb(0x0b1220), rgb(0x070c18), rgb(0xe2e8f0)];
        let light = [rgb(0xf8fafc), rgb(0xe2e8f0), rgb(0x0f172a)];
        let choices = vec![
            Choice::new("dark", t("appearance.themeDark"), ChoiceArt::Swatch { base: rgb(0x1c1d21), panel: rgb(0x141518), ink: rgb(0xffffff) })
                .desc(t("appearance.themeDarkDesc")),
            Choice::new("dark_v2", t("appearance.themeDarkV2"), ChoiceArt::Swatch { base: dark_v2[0], panel: dark_v2[1], ink: dark_v2[2] })
                .desc(t("appearance.themeDarkV2Desc")),
            Choice::new("light", t("appearance.themeLight"), ChoiceArt::Swatch { base: light[0], panel: light[1], ink: light[2] })
                .desc(t("appearance.themeLightDesc")),
            Choice::new("system", t("appearance.themeSystem"), ChoiceArt::Split { left: dark_v2, right: light })
                .desc(t("appearance.themeSystemDesc")),
        ];
        self.choice_group(
            "theme",
            choices,
            selected,
            2,
            |this, value, cx| {
                if let Some(state) = this.settings.as_mut() {
                    state.appearance.theme = value.to_owned();
                    if value == "custom" {
                        if state.appearance.accent_color.is_none() {
                            state.appearance.accent_color = Some(format!("{:.0}", crate::theme::random_hue()));
                        }
                    } else {
                        state.appearance.accent_color = None;
                        state.appearance.color_mode = "dark".to_owned();
                        state.appearance.color_intensity = "vivid".to_owned();
                    }
                }
                let (hue, mode, intensity) = this
                    .settings
                    .as_ref()
                    .map(|state| (state.appearance.accent_color.clone(), state.appearance.color_mode.clone(), state.appearance.color_intensity.clone()))
                    .unwrap_or((None, "dark".to_owned(), "vivid".to_owned()));
                crate::theme::apply(value, hue.and_then(|hue| hue.parse().ok()), &mode, &intensity, crate::theme::system_is_light(cx.window_appearance()));
                this.thaw_shell();
                cx.refresh_windows();
            },
            cx,
        )
    }

    pub(super) fn nav_group(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.settings.as_ref().unwrap().appearance.navigation_layout.clone();
        let choices = vec![
            Choice::new("horizontal", t("appearance.horizontalNav"), ChoiceArt::Navigation { vertical: false }).desc(t("appearance.horizontalNavDesc")),
            Choice::new(
                "vertical",
                t("appearance.verticalNav"),
                ChoiceArt::Navigation { vertical: true },
            )
            .desc(t("appearance.verticalNavDesc")),
        ];
        self.choice_group(
            "nav",
            choices,
            selected,
            2,
            |this, value, _| {
                if let Some(state) = this.settings.as_mut() {
                    state.appearance.navigation_layout = value.to_owned();
                }
            },
            cx,
        )
    }

    pub(super) fn font_group(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.settings.as_ref().unwrap().appearance.font_size.clone();
        let sample = |size: f32| ChoiceArt::Sample { text: "Aa".into(), size };
        let choices = vec![
            Choice::new("small", t("appearance.fontSmall"), sample(16.0)).desc(t("appearance.fontSmallDesc")),
            Choice::new("medium", t("appearance.fontMedium"), sample(22.0)).desc(t("appearance.fontMediumDesc")),
            Choice::new("large", t("appearance.fontLarge"), sample(30.0)).desc(t("appearance.fontLargeDesc")),
        ];
        self.choice_group(
            "font",
            choices,
            selected,
            3,
            |this, value, _| {
                if let Some(state) = this.settings.as_mut() {
                    state.appearance.font_size = value.to_owned();
                }
            },
            cx,
        )
    }

    pub(super) fn density_group(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.settings.as_ref().unwrap().appearance.message_density.clone();
        let choices = vec![
            Choice::new("comfortable", t("appearance.comfortableLabel"), ChoiceArt::Messages {
                compact: false, messages: [t("appearance.previewMsg1"), t("appearance.previewMsg2")],
            }).desc(t("appearance.comfortableDescFull")),
            Choice::new("compact", t("appearance.compactLabel"), ChoiceArt::Messages {
                compact: true, messages: [t("appearance.previewMsg1"), t("appearance.previewMsg2")],
            }).desc(t("appearance.compactDescFull")),
        ];
        self.choice_group(
            "density",
            choices,
            selected,
            2,
            |this, value, _| {
                if let Some(state) = this.settings.as_mut() {
                    state.appearance.message_density = value.to_owned();
                }
            },
            cx,
        )
    }

    pub(super) fn language_group(&mut self, cx: &mut Context<Self>) -> AnyElement {
        use jubbio_ui::{Select, SelectLeading};
        let state = self.settings.as_ref().unwrap();
        let rtl = crate::i18n::rtl();
        let selected = SharedString::from(state.language_time.language.clone());
        let detected_language = LANGUAGE_OPTIONS.iter()
            .find(|(code, _, _)| *code == crate::i18n::default_language())
            .map(|(_, label, _)| *label).unwrap_or("English");
        let automatic = crate::i18n::format("languageTime.automatic", &[("language", detected_language)]);
        let mut select = Select::new("settings-language", Some(selected))
            .full_width()
            .roomy_list()
            .rtl(rtl)
            .height(52.)
            .disabled(state.saving)
            .surface(alpha(Theme::surface_inset(), 0.4), Theme::border_subtle())
            .option("auto", automatic)
            .option_visual(SelectLeading::Asset("icons/solar-global-bold-duotone.svg"));
        for &(code, label, flag) in LANGUAGE_OPTIONS {
            select = select.option(code, label).option_visual(SelectLeading::Asset(flag));
        }
        div().w_full().min_w_0().flex().flex_col().gap(px(8.))
            .child(select.on_change(cx.listener(|this, value: &SharedString, _, cx| {
                let Some(state) = this.settings.as_mut() else { return };
                if state.saving || state.active != Tab::LanguageTime { return; }
                state.language_time.language = value.to_string();
                if crate::i18n::set_language(value.as_ref()) {
                    this.thaw_shell();
                    cx.refresh_windows();
                }
                this.settings_recompute_dirty();
                cx.notify();
            })))
            .child(
                div().w_full().min_w_0().flex().flex_wrap().gap_x(px(3.))
                    .when(rtl, |row| row.flex_row_reverse().text_right())
                    .text_size(px(11.)).line_height(px(18.)).text_color(Theme::text_muted())
                    .child(div().min_w_0().child(t("languageTime.translationNotice")))
                    .child(
                        div().id("language-mail").cursor_pointer().text_color(Theme::accent_primary_text())
                            .hover(|s| s.underline())
                            .on_click(|_, _, cx| cx.open_url("mailto:language@jubbio.com"))
                            .child("language@jubbio.com"),
                    ),
            ).into_any_element()
    }

    pub(super) fn clock_group(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.settings.as_ref().unwrap();
        let selected = &state.language_time.clock_format;
        let rtl = crate::i18n::rtl();
        let now = chrono::Local::now();
        let preview = now.format(if selected == "12h" { "%-I:%M %p" } else { "%H:%M" }).to_string();
        let options = [
            ("24h", "languageTime.clock24", "languageTime.clock24Desc"),
            ("12h", "languageTime.clock12", "languageTime.clock12Desc"),
        ];
        let rows = options.into_iter().map(|(value, label, desc)| {
            let active = selected == value;
            div().id(value).w_full().flex().items_center().gap(px(12.)).px(px(16.)).py(px(12.))
                .when(rtl, |row| row.flex_row_reverse().text_right())
                .when(value == "12h", |row| row.border_t_1().border_color(Theme::border_default()))
                .when(active, |row| row.bg(Theme::accent_subtle()))
                .when(!state.saving, |row| row.cursor_pointer()
                    .when(!active, |row| row.hover(|s| s.bg(Theme::interactive_hover())))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let Some(state) = this.settings.as_mut() else { return };
                        if state.saving || state.active != Tab::LanguageTime { return; }
                        state.language_time.clock_format = value.to_owned();
                        this.settings_recompute_dirty();
                        cx.notify();
                    })))
                .child(
                    div().size(px(16.)).flex_none().flex().items_center().justify_center()
                        .rounded_full().border_2().border_color(Theme::border_strong())
                        .when(active, |radio| radio.border_color(Theme::accent_primary()).bg(Theme::accent_primary())
                            .child(div().size(px(6.)).rounded_full().bg(Theme::surface_raised()))),
                )
                .child(
                    div().flex_1().min_w_0().flex().flex_col().gap(px(4.))
                        .child(
                            div().flex().items_center().flex_wrap().gap_x(px(8.)).min_h(px(18.))
                                .when(rtl, |title| title.flex_row_reverse())
                                .text_size(px(14.)).line_height(px(16.)).font_weight(FontWeight::MEDIUM)
                                .text_color(if active { Theme::accent_primary_text() } else { Theme::text_secondary() })
                                .child(t(label))
                                .when(value == "24h", |title| title.child(
                                    div().px(px(6.)).py(px(2.)).rounded(px(4.))
                                        .text_size(px(10.)).line_height(px(14.)).text_color(Theme::text_muted())
                                        .bg(alpha(Theme::surface_overlay(), 0.8)).child(t("appearance.default")),
                                )),
                        )
                        .child(div().text_size(px(11.)).line_height(px(15.)).text_color(Theme::text_muted()).child(t(desc))),
                )
        });
        div().w_full().flex().flex_wrap().gap(px(16.)).items_start()
            .when(rtl, |row| row.flex_row_reverse())
            .child(
                div().min_w_0().flex_basis(px(240.)).map(|mut col| { col.style().flex_grow = Some(7.); col }).rounded(px(12.)).overflow_hidden()
                    .bg(alpha(Theme::surface_raised(), 0.5)).border_1().border_color(Theme::border_default())
                    .children(rows),
            )
            .child(
                div().min_w_0().flex_basis(px(112.)).map(|mut col| { col.style().flex_grow = Some(3.); col }).h(px(125.)).flex().items_center().justify_center()
                    .rounded(px(8.)).bg(Theme::surface_base()).border_1().border_color(Theme::border_default())
                    .text_size(px(if self.viewport_w < 1080. && selected == "12h" { 23. } else { 30. })).font_family("Consolas").font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::text_secondary()).child(preview),
            )
            .into_any_element()
    }
}
