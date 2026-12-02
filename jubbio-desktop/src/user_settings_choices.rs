//! The pick-one groups of the Appearance and Language & time pages, drawn with the kit's `ChoiceGroup` (tiles that
//! show what each option looks like). Behaviour (what a pick changes, how the theme is applied) is the web's.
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
                "theme" | "nav" | "density" | "language" | "clock" => ChoiceStyle::Tiles,
                _ => ChoiceStyle::current(),
            })
            .compact(matches!(id, "nav" | "density" | "clock"))
            .list(id == "language")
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
        let has_nexus = self.has_nexus();
        let dark_v2 = [rgb(0x0b1220), rgb(0x070c18), rgb(0xe2e8f0)];
        let light = [rgb(0xf8fafc), rgb(0xe2e8f0), rgb(0x0f172a)];
        let mut choices = vec![
            Choice::new("dark", t("appearance.themeDark"), ChoiceArt::Swatch { base: rgb(0x1c1d21), panel: rgb(0x141518), ink: rgb(0xffffff) })
                .desc(t("appearance.themeDarkDesc")),
            Choice::new("dark_v2", t("appearance.themeDarkV2"), ChoiceArt::Swatch { base: dark_v2[0], panel: dark_v2[1], ink: dark_v2[2] })
                .desc(t("appearance.themeDarkV2Desc")),
            Choice::new("light", t("appearance.themeLight"), ChoiceArt::Swatch { base: light[0], panel: light[1], ink: light[2] })
                .desc(t("appearance.themeLightDesc")),
            Choice::new("system", t("appearance.themeSystem"), ChoiceArt::Split { left: dark_v2, right: light })
                .desc(t("appearance.themeSystemDesc")),
        ];
        if has_nexus {
            choices.push(
                Choice::new("custom", t("appearance.customColor"), ChoiceArt::Swatch { base: rgb(0x111827), panel: Theme::accent_primary(), ink: rgb(0xffffff) })
                    .desc(t("appearance.customColorDesc")),
            );
        }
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
        let selected = self.settings.as_ref().unwrap().language_time.language.clone();
        let detected_language = LANGUAGE_OPTIONS.iter()
            .find(|(code, _, _)| *code == crate::i18n::language())
            .map(|(_, label, _)| *label).unwrap_or("English");
        let automatic = crate::i18n::format("languageTime.automatic", &[("language", detected_language)]);
        let mut choices = vec![
            Choice::new("auto", automatic, ChoiceArt::Icon("icons/solar-global-bold-duotone.svg")),
        ];
        choices.extend(LANGUAGE_OPTIONS.iter().map(|&(code, label, flag)| {
            Choice::new(code, label, ChoiceArt::Image(flag))
        }));
        self.choice_group(
            "language",
            choices,
            selected,
            3,
            |this, value, _| {
                if let Some(state) = this.settings.as_mut() {
                    state.language_time.language = value.to_owned();
                }
            },
            cx,
        )
    }

    pub(super) fn clock_group(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.settings.as_ref().unwrap().language_time.clock_format.clone();
        let time = |text: &str| ChoiceArt::Sample { text: text.to_owned().into(), size: 24.0 };
        let choices = vec![
            Choice::new("24h", t("languageTime.clock24"), time("14:30")).desc(t("languageTime.clock24Desc")),
            Choice::new("12h", t("languageTime.clock12"), time("2:30 PM")).desc(t("languageTime.clock12Desc")),
        ];
        self.choice_group(
            "clock",
            choices,
            selected,
            2,
            |this, value, _| {
                if let Some(state) = this.settings.as_mut() {
                    state.language_time.clock_format = value.to_owned();
                }
            },
            cx,
        )
    }
}
