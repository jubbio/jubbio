//! `GuildOnboarding.tsx` as a member sees it: the full-screen journey (welcome, one screen per pre-join question, summary)
//! and the guide dialog with its tabs. The settings editor shows it with the draft (nothing is submitted, no role is granted);
//! a member who still has to answer gets it with the real data, and finishing saves the answers.
use crate::{
    home::HomeView,
    i18n::{format as t_format, tr},
    input::{Edited, TextInput},
    rest::onboarding::{OnboardingConfig, OnboardingPrompt, OnboardingTaskCompletion},
    theme::{alpha, tw, Theme},
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString, Window};
use crate::ui::icon;
use std::collections::HashMap;

/// `color-mix(in srgb, a t%, b)`.
pub(crate) fn mix(a: gpui::Rgba, b: gpui::Rgba, t: f32) -> gpui::Rgba {
    gpui::Rgba { r: a.r * t + b.r * (1.0 - t), g: a.g * t + b.g * (1.0 - t), b: a.b * t + b.b * (1.0 - t), a: 1.0 }
}

pub(crate) const fn rgb(value: u32) -> gpui::Rgba {
    gpui::Rgba { r: ((value >> 16) & 255) as f32 / 255.0, g: ((value >> 8) & 255) as f32 / 255.0, b: (value & 255) as f32 / 255.0, a: 1.0 }
}

/// A `.pastel` card: its own paper colour, ink and key colour; every text / surface token follows from them.
#[derive(Clone, Copy)]
pub(crate) struct Tone {
    pub bg: gpui::Rgba,
    pub ink: gpui::Rgba,
    pub key: gpui::Rgba,
}

impl Tone {
    const fn new(bg: u32, ink: u32, key: u32) -> Self {
        Self { bg: rgb(bg), ink: rgb(ink), key: rgb(key) }
    }
    pub fn secondary(&self) -> gpui::Rgba {
        mix(self.ink, self.bg, 0.85)
    }
    pub fn tertiary(&self) -> gpui::Rgba {
        mix(self.ink, self.bg, 0.72)
    }
    pub fn muted(&self) -> gpui::Rgba {
        mix(self.ink, self.bg, 0.66)
    }
    pub fn inset(&self) -> gpui::Rgba {
        mix(self.key, self.bg, 0.15)
    }
    pub fn border(&self) -> gpui::Rgba {
        mix(self.key, self.bg, 0.24)
    }
}

/// mint, lavender, peach, cream: the tone of step 1..4.
pub(crate) const TONES: [Tone; 4] = [
    Tone::new(0xd0e3d8, 0x203a32, 0x41745f),
    Tone::new(0xdfd5ef, 0x322543, 0x7952a0),
    Tone::new(0xedc9ae, 0x4c3025, 0x93583e),
    Tone::new(0xf3eddc, 0x302d25, 0x766539),
];


/// The state of one run through the journey.
#[derive(Default, Clone)]
pub(crate) struct Journey {
    pub step: usize,
    /// The guide dialog (after the journey, or from the tab strip).
    pub guide: bool,
    pub tab: usize,
    pub answers: HashMap<String, Vec<String>>,
    pub tasks: Vec<String>,
    pub dropdown: Option<String>,
    pub hidden: Vec<String>,
    pub selected: Vec<String>,
    pub search: Option<Entity<TextInput>>,
}

/// Where the data of the journey is (React shows the screen while it loads, and a retry when it could not).
#[derive(Clone, PartialEq, Default)]
pub(crate) enum Load {
    #[default]
    Ready,
    Loading,
    Failed(String),
}

/// A member who still has to answer: the real data and the answers on their way to the server.
pub(crate) struct MemberJourney {
    pub load: Load,
    pub guild: String,
    pub config: OnboardingConfig,
    pub revision: i64,
    pub version: i64,
    pub j: Journey,
    pub saving: bool,
    pub author: Option<(String, Option<String>)>,
    /// An administrator looking at the journey as a new member: a bar leads back to the settings, nothing is saved.
    pub dismissible: bool,
}

/// Everything the screens read, from the editor's draft or from a member's data.
#[derive(Clone)]
pub(crate) struct JourneyView {
    /// The editor's preview: dismissible, nothing is saved.
    pub preview: bool,
    pub name: String,
    pub icon_url: Option<String>,
    pub config: OnboardingConfig,
    pub j: Journey,
    pub roles: Vec<(String, String, i64)>,
    pub channels: Vec<(String, String, String)>,
    pub authors: Vec<(String, String)>,
    pub me_name: String,
    pub load: Load,
}

fn onboarding_color(config: &OnboardingConfig) -> (gpui::Rgba, gpui::Rgba) {
    let color = config
        .accent_color
        .as_deref()
        .and_then(|v| v.strip_prefix('#'))
        .and_then(|v| u32::from_str_radix(v, 16).ok())
        .unwrap_or(0x78e609);
    let rgb = gpui::rgb(color);
    let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    let luminance = lin(rgb.r) * 0.2126 + lin(rgb.g) * 0.7152 + lin(rgb.b) * 0.0722;
    (rgb, if luminance > 0.179 { gpui::rgb(0x000000) } else { gpui::rgb(0xffffff) })
}

const AMBER: gpui::Rgba = rgb(0xd9a441);

impl HomeView {
    /// A remote picture through the image store (it is queued until it is ready); `size` fixes the box, else it fills.
    pub(crate) fn remote_picture(&mut self, url: &str, side: u32, size: Option<f32>, radius: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let image = self.images.get(url, side, cx)?;
        let mut picture = crate::media::picture(image, url).object_fit(gpui::ObjectFit::Cover);
        picture = match size {
            Some(size) => picture.size(px(size)).flex_none(),
            None => picture.size_full(),
        };
        if radius > 0.0 {
            picture = picture.rounded(px(radius));
        }
        Some(picture.into_any_element())
    }

    /// `AnswerEmoji`: a guild emoji `<:name:id>` or a unicode emoji as its Twemoji picture.
    pub(crate) fn emoji_picture(&mut self, value: &str, size: f32, cx: &mut Context<Self>) -> AnyElement {
        let url = if value.starts_with('<') {
            let inner = value.trim_matches(|c| c == '<' || c == '>');
            let parts: Vec<&str> = inner.split(':').collect();
            parts.last().map(|id| crate::chat::emoji::guild_emoji_url(id, parts.first() == Some(&"a")))
        } else {
            Some(crate::chat::emoji::twemoji_url(value))
        };
        let side = (size * 2.0) as u32;
        url.and_then(|url| self.images.get(&url, side, cx))
            .map(|image| {
                crate::media::picture(image, value).size(px(size)).flex_none().object_fit(gpui::ObjectFit::Contain).into_any_element()
            })
            .unwrap_or_else(|| div().size(px(size)).flex_none().into_any_element())
    }

    /// The state of the journey that is running: the member's, else the editor's preview.
    pub(crate) fn journey_state(&mut self) -> Option<&mut Journey> {
        if self.member_journey.is_some() {
            return self.member_journey.as_mut().map(|m| &mut m.j);
        }
        self.ss_orientation_journey_state()
    }

    fn journey_state_of(&mut self, preview: bool) -> Option<&mut Journey> {
        if preview {
            self.ss_orientation_journey_state()
        } else {
            self.member_journey.as_mut().map(|m| &mut m.j)
        }
    }

    pub(crate) fn journey_toggle(&mut self, prompt: &str, option: &str, single: bool, cx: &mut Context<Self>) {
        if let Some(j) = self.journey_state() {
            let list = j.answers.entry(prompt.to_owned()).or_default();
            if list.iter().any(|i| i == option) {
                list.retain(|i| i != option);
            } else {
                if single {
                    list.clear();
                }
                list.push(option.to_owned());
            }
            cx.notify();
        }
    }

    /// "Back to settings" / "Enter the server": closes the preview, or the journey of a member.
    pub(crate) fn journey_close(&mut self, cx: &mut Context<Self>) {
        if let Some(journey) = self.member_journey.take() {
            if journey.dismissible {
                // back to the orientation settings the member view was opened from
                self.open_server_settings(journey.guild.clone(), cx);
                self.select_server_tab("orientation", cx);
            }
            cx.notify();
        } else {
            self.ss_orientation_close_preview(cx);
        }
    }

    fn role_chip(roles: &[(String, String, i64)], id: &str) -> AnyElement {
        let role = roles.iter().find(|r| r.0 == id);
        div()
            .max_w_full()
            .px(px(8.0))
            .py(px(2.0))
            .flex()
            .items_center()
            .gap(px(6.0))
            .rounded_full()
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_inset(), 0.5))
            .text_size(px(11.0))
            .line_height(px(16.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_secondary())
            .child(div().size(px(8.0)).flex_none().rounded_full().bg(match role.map(|r| r.2) {
                Some(color) if color != 0 => gpui::rgb(color as u32),
                _ => Theme::text_muted(),
            }))
            .child(div().truncate().child(SharedString::from(
                role.map(|r| r.1.clone()).unwrap_or_else(|| t_format("orientation.unavailableOption", &[("id", id)])),
            )))
            .into_any_element()
    }

    fn role_chips(roles: &[(String, String, i64)], ids: &[String]) -> AnyElement {
        div().flex().flex_wrap().gap(px(6.0)).children(ids.iter().map(|id| Self::role_chip(roles, id))).into_any_element()
    }

    fn indicator(checked: bool, round: bool, color: gpui::Rgba, ink: gpui::Rgba) -> gpui::Div {
        div()
            .mt(px(2.0))
            .size(px(20.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .when(round, |d| d.rounded_full())
            .when(!round, |d| d.rounded(px(6.0)))
            .border_1()
            .when(checked, |d| d.border_color(color).bg(color))
            .when(!checked, |d| d.border_color(Theme::border_strong()).bg(alpha(Theme::surface_inset(), 0.4)))
            .children(checked.then(|| icon("icons/lucide-check.svg", 14.0, ink)))
    }

    /// The option cards of a question (`variant = "options"` of `OnboardingQuestions`).
    fn journey_options(&mut self, v: &JourneyView, prompt: &OnboardingPrompt, chosen: &[String], color: gpui::Rgba, ink: gpui::Rgba, cx: &mut Context<Self>) -> AnyElement {
        let channels = v.channels.clone();
        let mut grid = div().w_full().grid().grid_cols(2).gap(px(10.0));
        for option in &prompt.options {
            let checked = chosen.contains(&option.id);
            let names: Vec<&String> = channels.iter().filter(|c| option.channel_ids.contains(&c.0)).map(|c| &c.1).collect();
            let (p, o, single) = (prompt.id.clone(), option.id.clone(), prompt.single_select);
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("ss-preview-option-{}", option.id)))
                    .min_w_0()
                    .p(px(16.0))
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .rounded(px(12.0))
                    .border_1()
                    .cursor_pointer()
                    .when(checked, |d| d.border_color(color).bg(mix(color, Theme::surface_raised(), 0.09)))
                    .when(!checked, |d| d.border_color(Theme::border_default()).bg(Theme::surface_raised()).hover(|s| s.bg(Theme::surface_inset())))
                    .on_click(cx.listener(move |this, _, _, cx| this.journey_toggle(&p, &o, single, cx)))
                    .child(
                        div()
                            .size(px(36.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(9.0))
                            .bg(Theme::surface_inset())
                            .child(if option.emoji.is_empty() {
                                icon("icons/solar-stars-bold-duotone.svg", 20.0, Theme::text_tertiary()).into_any_element()
                            } else {
                                self.emoji_picture(&option.emoji, 20.0, cx)
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(option.title.clone())),
                            )
                            .when(!option.description.is_empty(), |d| {
                                d.child(
                                    div()
                                        .mt(px(2.0))
                                        .text_size(px(12.0))
                                        .line_height(px(18.0))
                                        .text_color(Theme::text_muted())
                                        .child(SharedString::from(option.description.clone())),
                                )
                            })
                            .when(!names.is_empty() || !option.role_ids.is_empty(), |d| {
                                d.child(
                                    div()
                                        .mt(px(8.0))
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(6.0))
                                        .children(names.iter().take(3).map(|name| {
                                            div()
                                                .px(px(7.0))
                                                .py(px(2.0))
                                                .rounded(px(6.0))
                                                .bg(Theme::surface_inset())
                                                .text_size(px(11.0))
                                                .text_color(Theme::text_secondary())
                                                .child(SharedString::from(format!("# {name}")))
                                        }))
                                        .when(names.len() > 3, |d| {
                                            d.child(
                                                div()
                                                    .px(px(7.0))
                                                    .py(px(2.0))
                                                    .rounded(px(6.0))
                                                    .bg(Theme::surface_inset())
                                                    .text_size(px(11.0))
                                                    .text_color(Theme::text_secondary())
                                                    .child(format!("+{}", names.len() - 3)),
                                            )
                                        })
                                        .children((!option.role_ids.is_empty()).then(|| Self::role_chips(&v.roles, &option.role_ids))),
                                )
                            }),
                    )
                    .child(Self::indicator(checked, single, color, ink)),
            );
        }
        grid.into_any_element()
    }

    /// The journey (welcome, questions, summary) and the guide dialog; `member` picks the real one over the preview.
    pub(crate) fn journey_layer(&mut self, member: bool, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let v = if member { self.member_journey_view()? } else { self.ss_orientation_journey_view()? };
        let (name, config, answers) = (v.name.clone(), v.config.clone(), v.j.answers.clone());
        let p = &v.j;
        let icon_url = v.icon_url.clone();
        let (step, in_guide) = (p.step, p.guide);
        let (color, ink) = onboarding_color(&config);
        let base = Theme::surface_base();
        let _ = window;
        if in_guide {
            return Some(self.journey_guide_dialog(&v, color, ink, cx));
        }

        let before: Vec<&OnboardingPrompt> = config.prompts.iter().filter(|p| p.in_onboarding).collect();
        let last_step = before.len() + 1;
        let current = (step > 0 && step <= before.len()).then(|| before[step - 1].clone());
        let chosen_ids = |p: &OnboardingPrompt| answers.get(&p.id).cloned().unwrap_or_default();
        let current_roles: Vec<String> = current
            .as_ref()
            .map(|p| {
                let chosen = chosen_ids(p);
                let mut ids: Vec<String> = Vec::new();
                for option in p.options.iter().filter(|o| chosen.contains(&o.id)) {
                    for id in &option.role_ids {
                        if !ids.contains(id) {
                            ids.push(id.clone());
                        }
                    }
                }
                ids
            })
            .unwrap_or_default();
        let next_disabled = current.as_ref().is_some_and(|p| p.required && chosen_ids(p).is_empty());

        // roles and channels of the summary
        let mut chosen_roles: Vec<String> = Vec::new();
        let mut visible: Vec<String> = config.default_channel_ids.clone();
        for prompt in &config.prompts {
            let chosen = chosen_ids(prompt);
            for option in prompt.options.iter().filter(|o| chosen.contains(&o.id)) {
                for id in &option.role_ids {
                    if !chosen_roles.contains(id) {
                        chosen_roles.push(id.clone());
                    }
                }
                for id in &option.channel_ids {
                    if !visible.contains(id) {
                        visible.push(id.clone());
                    }
                }
            }
        }
        let channels = v.channels.clone();

        // ---- the bar ----
        let rounded_corner = member && self.nav_vertical();
        let bar = div()
            .when(rounded_corner, |d| d.rounded_tl(px(12.0)))
            .px(px(16.0))
            .py(px(8.0))
            .flex()
            .items_center()
            .gap(px(16.0))
            .bg(color)
            .text_color(ink)
            .child(
                div()
                    .id("ss-preview-back")
                    .px(px(10.0))
                    .py(px(5.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(ink)
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .cursor_pointer()
                    .hover(move |s| s.bg(alpha(ink, 0.1)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.journey_close(cx);
                    }))
                    .child(icon("icons/solar-arrow-left-linear.svg", 16.0, ink))
                    .child(tr("orientation.backToSettings")),
            )
            .child(
                div()
                    .flex_1()
                    .pr(px(120.0))
                    .text_center()
                    .text_size(px(13.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .child(tr("orientation.viewingAsMember")),
            );

        let icon_img = icon_url.as_deref().and_then(|url| self.images.get(url, 160, cx));
        let server_icon = |size: f32, radius: f32, text: f32| -> AnyElement {
            match icon_img.clone() {
                Some(image) => crate::media::picture(image, format!("journey-icon-{size}")).size(px(size)).flex_none().object_fit(gpui::ObjectFit::Cover).rounded(px(radius)).into_any_element(),
                None => div()
                    .size(px(size))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(radius))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(Theme::surface_inset())
                    .text_size(px(text))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(Theme::text_primary())
                    .child(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into()))
                    .into_any_element(),
            }
        };

        // ---- the body ----
        let load = v.load.clone();
        let ready = load == Load::Ready;
        let body: AnyElement = if let Load::Failed(message) = &load {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .text_center()
                .child(icon("icons/solar-danger-triangle-bold-duotone.svg", 32.0, gpui::rgb(0xfbbf24)))
                .child(div().text_size(px(14.0)).child(SharedString::from(message.clone())))
                .child(
                    div()
                        .id("journey-retry")
                        .px(px(24.0))
                        .py(px(10.0))
                        .rounded_full()
                        .bg(color)
                        .text_color(ink)
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .cursor_pointer()
                        .child(tr("orientation.retry"))
                        .on_click(cx.listener(|this, _, _, cx| this.member_journey_retry(cx))),
                )
                .into_any_element()
        } else if load == Load::Loading {
            crate::ui::spinner("journey-loading", 32.0, Theme::text_primary()).into_any_element()
        } else if step == 0 {
            div()
                .max_w(px(640.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.0))
                .text_center()
                .child(
                    div()
                        .size(px(160.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(40.0))
                        .overflow_hidden()
                        .bg(Theme::surface_overlay())
                        .child(server_icon(160.0, 40.0, 64.0)),
                )
                .child(
                    div()
                        .mt(px(14.0))
                        .text_size(px(20.0))
                        .line_height(px(28.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_primary())
                        .child(t_format("orientation.screenWelcome", &[("name", &name)])),
                )
                .child(
                    div()
                        .text_size(px(36.0))
                        .line_height(px(41.0))
                        .font(crate::theme::inter(FontWeight::BOLD))
                        .text_color(Theme::text_primary())
                        .child(tr("orientation.screenCustomize")),
                )
                .child(
                    div()
                        .max_w(px(448.0))
                        .text_size(px(14.0))
                        .line_height(px(23.0))
                        .text_color(Theme::text_secondary())
                        .child(tr("orientation.screenIntro")),
                )
                .child(
                    div()
                        .id("ss-preview-start")
                        .mt(px(18.0))
                        .px(px(28.0))
                        .py(px(12.0))
                        .rounded(px(12.0))
                        .bg(color)
                        .text_size(px(15.0))
                        .font(crate::theme::inter(FontWeight::BOLD))
                        .text_color(ink)
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(o) = this.journey_state() {
                                o.step = 1;
                                cx.notify();
                            }
                        }))
                        .child(tr("orientation.getStarted")),
                )
                .into_any_element()
        } else {
            let content: AnyElement = if let Some(prompt) = &current {
                let chosen = chosen_ids(prompt);
                let options = self.journey_options(&v, prompt, &chosen, color, ink, cx);
                let options = if prompt.r#type == 1 {
                    // a drop-down: the count of the chosen answers opens the list
                    let open = p.dropdown.as_deref() == Some(prompt.id.as_str());
                    let target = prompt.id.clone();
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            div()
                                .id("ss-preview-dropdown")
                                .h(px(44.0))
                                .px(px(14.0))
                                .flex()
                                .items_center()
                                .justify_between()
                                .rounded(px(12.0))
                                .border_1()
                                .border_color(Theme::border_default())
                                .bg(alpha(Theme::surface_overlay(), 0.4))
                                .text_size(px(14.0))
                                .text_color(Theme::text_secondary())
                                .cursor_pointer()
                                .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.6)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(o) = this.journey_state() {
                                        o.dropdown = if o.dropdown.as_deref() == Some(target.as_str()) { None } else { Some(target.clone()) };
                                        cx.notify();
                                    }
                                }))
                                .child(t_format("orientation.selected", &[("count", &chosen.len().to_string())]))
                                .child(icon(if open { "icons/solar-alt-arrow-up-linear.svg" } else { "icons/solar-alt-arrow-down-linear.svg" }, 16.0, Theme::text_tertiary())),
                        )
                        .children(open.then_some(options))
                        .into_any_element()
                } else {
                    options
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    .child(
                        div()
                            .child(
                                div()
                                    .text_size(px(24.0))
                                    .line_height(px(31.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(prompt.title.clone())),
                            )
                            .child(
                                div()
                                    .mt(px(8.0))
                                    .text_size(px(13.0))
                                    .line_height(px(21.0))
                                    .text_color(Theme::text_muted())
                                    .child(tr(if prompt.single_select { "orientation.pickOne" } else { "orientation.selectAllThatApply" })),
                            ),
                    )
                    .child(options)
                    .into_any_element()
            } else {
                let section = |icon_path: &'static str, title: &str, count: usize, content: AnyElement| {
                    div()
                        .py(px(20.0))
                        .border_t_1()
                        .border_color(Theme::border_default())
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(9.0))
                                .child(icon(icon_path, 16.0, Theme::text_tertiary()))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(13.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(Theme::text_secondary())
                                        .child(SharedString::from(title.to_owned())),
                                )
                                .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(count.to_string())),
                        )
                        .child(content)
                };
                let mut list = div()
                    .flex()
                    .flex_col()
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(Theme::surface_overlay());
                let rows: Vec<&(String, String, String)> = channels.iter().filter(|c| visible.contains(&c.0)).collect();
                for (index, channel) in rows.iter().enumerate() {
                    list = list.child(
                        div()
                            .px(px(12.0))
                            .py(px(10.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .text_size(px(13.0))
                            .text_color(Theme::text_secondary())
                            .when(index > 0, |d| d.border_t_1().border_color(Theme::border_subtle()))
                            .child(icon(
                                if matches!(channel.2.as_str(), "voice" | "stage") { "icons/solar-volume-loud-bold-duotone.svg" } else { "icons/solar-hashtag-linear.svg" },
                                16.0,
                                Theme::text_muted(),
                            ))
                            .child(div().flex_1().min_w_0().truncate().child(SharedString::from(channel.1.clone())))
                            .child(icon("icons/lucide-check.svg", 14.0, Theme::text_muted())),
                    );
                }
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .pb(px(24.0))
                            .flex()
                            .items_start()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .size(px(38.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(10.0))
                                    .border_1()
                                    .border_color(Theme::border_default())
                                    .bg(Theme::surface_overlay())
                                    .child(icon("icons/solar-check-circle-bold.svg", 20.0, color)),
                            )
                            .child(
                                div()
                                    .child(
                                        div()
                                            .text_size(px(20.0))
                                            .line_height(px(26.0))
                                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                            .text_color(Theme::text_primary())
                                            .child(tr("orientation.summaryTitle")),
                                    )
                                    .child(
                                        div()
                                            .mt(px(4.0))
                                            .text_size(px(13.0))
                                            .line_height(px(21.0))
                                            .text_color(Theme::text_muted())
                                            .child(tr("orientation.summaryDesc")),
                                    ),
                            ),
                    )
                    .child(section(
                        "icons/solar-shield-check-bold-duotone.svg",
                        tr("orientation.summaryRoles"),
                        chosen_roles.len(),
                        if chosen_roles.is_empty() {
                            div().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("orientation.noRoles")).into_any_element()
                        } else {
                            Self::role_chips(&v.roles, &chosen_roles)
                        },
                    ))
                    .child(section("icons/solar-hashtag-linear.svg", tr("orientation.yourChannels"), rows.len(), list.into_any_element()))
                    .into_any_element()
            };
            let hint: AnyElement = if current.is_some() && !current_roles.is_empty() {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(tr("orientation.selectionRoles"))
                    .child(Self::role_chips(&v.roles, &current_roles))
                    .into_any_element()
            } else {
                div().child(tr("orientation.changeLater")).into_any_element()
            };
            let finish = step >= last_step;
            div()
                .w_full()
                .max_w(px(720.0))
                .flex()
                .flex_col()
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(Theme::surface_raised())
                .child(
                    div()
                        .px(px(24.0))
                        .py(px(14.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(16.0))
                        .border_b_1()
                        .border_color(Theme::border_default())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .min_w_0()
                                .child(server_icon(32.0, 8.0, 14.0))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(13.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_secondary())
                                        .child(SharedString::from(name.clone())),
                                ),
                        )
                        .child(
                            div().flex_none().text_size(px(11.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM))).text_color(Theme::text_muted()).child(
                                if current.is_some() {
                                    t_format("orientation.questionOf", &[("current", &step.to_string()), ("total", &before.len().to_string())])
                                } else {
                                    tr("orientation.reviewSelection").to_owned()
                                },
                            ),
                        ),
                )
                .child(
                    div()
                        .h(px(2.0))
                        .w_full()
                        .bg(Theme::surface_inset())
                        .child(div().h_full().w(gpui::relative((step as f32 / last_step as f32).min(1.0))).bg(color)),
                )
                .child(
                    div()
                        .id("ss-preview-card-body")
                        .p(px(24.0))
                        .max_h(px(440.0))
                        .overflow_y_scroll()
                        .child(content),
                )
                .child(
                    div()
                        .px(px(24.0))
                        .py(px(16.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(20.0))
                        .border_t_1()
                        .border_color(Theme::border_default())
                        .child(div().max_w(px(300.0)).text_size(px(11.0)).line_height(px(17.6)).text_color(Theme::text_muted()).child(hint))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .children((step > 1).then(|| {
                                    div()
                                        .id("ss-preview-prev")
                                        .px(px(12.0))
                                        .py(px(9.0))
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .rounded(px(9.0))
                                        .text_size(px(13.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_secondary())
                                        .cursor_pointer()
                                        .hover(|s| s.bg(Theme::surface_overlay()))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(o) = this.journey_state() {
                                                o.step = o.step.saturating_sub(1);
                                                cx.notify();
                                            }
                                        }))
                                        .child(icon("icons/solar-arrow-left-linear.svg", 16.0, Theme::text_secondary()))
                                        .child(tr("orientation.previous"))
                                }))
                                .child(
                                    div()
                                        .id("ss-preview-next")
                                        .min_h(px(38.0))
                                        .px(px(16.0))
                                        .py(px(9.0))
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .rounded(px(9.0))
                                        .bg(color)
                                        .text_size(px(13.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(ink)
                                        .when(next_disabled, |d| d.opacity(0.45).cursor_not_allowed())
                                        .when(!next_disabled, |d| {
                                            d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                                this.journey_finish(last_step, cx);
                                            }))
                                        })
                                        .child(tr(if finish { "orientation.finish" } else { "orientation.next" }))
                                        .child(icon(if finish { "icons/lucide-check.svg" } else { "icons/solar-arrow-right-linear.svg" }, 16.0, ink)),
                                ),
                        ),
                )
                .into_any_element()
        };

        let screen = div()
            .id("ss-orientation-preview-screen")
            .absolute()
            .top_0()
            .bottom_0()
            .right_0()
            .left(px(if member && self.nav_vertical() { 72.0 } else { 0.0 }))
            // the server area has a rounded top-left corner next to the navigation
            .when(member && self.nav_vertical(), |d| d.rounded_tl(px(12.0)))
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .text_color(Theme::text_primary())
            .bg(gpui::linear_gradient(
                180.0,
                gpui::linear_color_stop(base, 0.0),
                gpui::linear_color_stop(mix(color, base, 0.12), 0.55),
            ))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(gpui::linear_gradient(
                        180.0,
                        gpui::linear_color_stop(alpha(mix(color, base, 0.28), 0.0), 0.5),
                        gpui::linear_color_stop(mix(color, base, 0.28), 1.0),
                    )),
            )
            .children(v.preview.then_some(bar))
            .child(div().relative().flex_1().p(px(32.0)).flex().items_center().justify_center().child(body))
            .children((step == 0 && ready).then(|| {
                div()
                    .relative()
                    .pb(px(24.0))
                    .text_center()
                    .text_size(px(12.0))
                    .text_color(alpha(Theme::text_primary(), 0.8))
                    .child(tr("orientation.privacyNote"))
            }));
        Some(gpui::deferred(screen).with_priority(215).into_any_element())
    }

    /// The guide dialog of the preview (header, the three tabs, the guide, "enter the server").
    fn journey_guide_dialog(&mut self, v: &JourneyView, color: gpui::Rgba, ink: gpui::Rgba, cx: &mut Context<Self>) -> AnyElement {
        let config = &v.config;
        let (tab, done) = (v.j.tab, v.j.tasks.clone());
        let answers = v.j.answers.clone();
        let channels = v.channels.clone();
        let me_name = v.me_name.clone();
        let author = v.authors.iter().find(|a| a.0 == config.guide.welcome_author_id).map(|a| a.1.clone());
        let welcome = config.guide.welcome.replace("[@username]", &me_name);
        let guide = &config.guide;

        let section_title = |text: &str| {
            div()
                .text_size(px(14.0))
                .line_height(px(20.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(Theme::text_secondary())
                .child(SharedString::from(text.to_owned()))
        };
        let mut guide_body = div().flex().flex_col().gap(px(20.0));
        if !guide.welcome.is_empty() {
            let tone = TONES[3];
            guide_body = guide_body.child(
                div()
                    .p(px(22.0))
                    .rounded(px(22.0))
                    .border_1()
                    .border_color(tone.border())
                    .bg(tone.bg)
                    .text_size(px(14.0))
                    .line_height(px(24.0))
                    .text_color(tone.ink)
                    .children(author.map(|a| {
                        div()
                            .mb(px(8.0))
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(tone.secondary())
                            .child(SharedString::from(a))
                    }))
                    .child(SharedString::from(welcome)),
            );
        }
        if !guide.tasks.is_empty() {
            let finished = guide.tasks.iter().filter(|t| done.contains(&t.id)).count();
            let mut tasks = div()
                .p(px(20.0))
                .rounded(px(22.0))
                .border_1()
                .border_color(Theme::border_default())
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(section_title(tr("orientation.tasks")))
                        .child(
                            div().text_size(px(12.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL))).text_color(Theme::text_muted()).child(t_format(
                                "orientation.tasksProgress",
                                &[("done", &finished.to_string()), ("total", &guide.tasks.len().to_string())],
                            )),
                        ),
                );
            for (index, task) in guide.tasks.iter().enumerate() {
                let is_done = done.contains(&task.id);
                let tone = TONES[index % 4];
                let id = task.id.clone();
                tasks = tasks.child(
                    div()
                        .id(SharedString::from(format!("ss-preview-task-{}", task.id)))
                        .w_full()
                        .p(px(16.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .rounded(px(17.0))
                        .border_1()
                        .border_color(if is_done { tone.key } else { tone.border() })
                        .bg(tone.bg)
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(o) = this.journey_state() {
                                let tasks = &mut o.tasks;
                                if tasks.contains(&id) {
                                    tasks.retain(|t| t != &id);
                                } else {
                                    tasks.push(id.clone());
                                }
                                cx.notify();
                            }
                        }))
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .text_size(px(12.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .when(is_done, |d| d.bg(if is_done { tone.secondary() } else { tone.inset() }).text_color(tone.bg))
                                .when(!is_done, |d| d.bg(tone.inset()).text_color(tone.secondary()))
                                .child(if is_done {
                                    icon("icons/solar-check-read-linear.svg", 16.0, tone.bg).into_any_element()
                                } else if let Some(picture) = task.icon_url.as_deref().filter(|u| !u.is_empty()).and_then(|url| self.remote_picture(url, 64, None, 8.0, cx)) {
                                    picture
                                } else {
                                    div().child((index + 1).to_string()).into_any_element()
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .line_height(px(22.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(tone.ink)
                                        .child(SharedString::from(task.title.clone())),
                                )
                                .when(!task.description.is_empty(), |d| {
                                    d.child(div().text_size(px(13.0)).line_height(px(19.0)).text_color(tone.tertiary()).child(SharedString::from(task.description.clone())))
                                })
                                .when(task.completion == Some(OnboardingTaskCompletion::Message) && !is_done, |d| {
                                    d.child(div().text_size(px(12.0)).text_color(tone.muted()).child(tr("orientation.taskDoneMessage")))
                                }),
                        )
                        .child(icon("icons/solar-alt-arrow-right-linear.svg", 16.0, tone.tertiary())),
                );
            }
            guide_body = guide_body.child(tasks);
        }
        let resources: Vec<&String> = guide.resource_channel_ids.iter().filter(|id| channels.iter().any(|c| &c.0 == *id)).collect();
        if !resources.is_empty() {
            let mut list = div().flex().flex_col().gap(px(8.0)).child(section_title(tr("orientation.resources")));
            for (index, id) in resources.iter().enumerate() {
                let meta = guide.resources.iter().find(|r| &r.channel_id == *id);
                let tone = TONES[index % 4];
                let title = meta
                    .map(|m| m.title.clone())
                    .filter(|t| !t.is_empty())
                    .or_else(|| channels.iter().find(|c| &c.0 == *id).map(|c| c.1.clone()))
                    .unwrap_or_default();
                list = list.child(
                    div()
                        .w_full()
                        .p(px(18.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .rounded(px(17.0))
                        .border_1()
                        .border_color(tone.border())
                        .bg(tone.bg)
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .bg(tone.inset())
                                .child(match meta.and_then(|m| m.icon_url.clone()).filter(|u| !u.is_empty()).and_then(|url| self.remote_picture(&url, 64, None, 8.0, cx)) {
                                    Some(picture) => picture,
                                    None => icon("icons/solar-book-bookmark-bold-duotone.svg", 16.0, tone.tertiary()).into_any_element(),
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().text_size(px(14.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(tone.ink).child(SharedString::from(title)))
                                .children(meta.filter(|m| !m.description.is_empty()).map(|m| {
                                    div().truncate().text_size(px(12.0)).text_color(tone.tertiary()).child(SharedString::from(m.description.clone()))
                                })),
                        )
                        .child(icon("icons/solar-alt-arrow-right-linear.svg", 16.0, tone.tertiary())),
                );
            }
            guide_body = guide_body.child(list);
        }

        // the questions tab: every question as cards
        let mut questions = div().flex().flex_col().gap(px(28.0));
        for (index, prompt) in config.prompts.iter().enumerate() {
            let chosen = answers.get(&prompt.id).cloned().unwrap_or_default();
            let mut grid = div().w_full().grid().grid_cols(2).gap(px(12.0));
            for (n, option) in prompt.options.iter().enumerate() {
                let tone = TONES[[1, 0, 2, 3][n % 4]];
                let checked = chosen.contains(&option.id);
                let (p, o, single) = (prompt.id.clone(), option.id.clone(), prompt.single_select);
                grid = grid.child(
                    div()
                        .id(SharedString::from(format!("ss-preview-card-{}", option.id)))
                        .min_w_0()
                        .min_h(px(112.0))
                        .p(px(18.0))
                        .flex()
                        .items_start()
                        .gap(px(14.0))
                        .rounded(px(22.0))
                        .border_1()
                        .border_color(if checked { tone.key } else { tone.border() })
                        .bg(if checked { mix(tone.key, tone.bg, 0.12) } else { tone.bg })
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| this.journey_toggle(&p, &o, single, cx)))
                        .child(
                            div()
                                .size(px(42.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(14.0))
                                .bg(tone.inset())
                                .child(if option.emoji.is_empty() {
                                    icon("icons/solar-stars-bold-duotone.svg", 20.0, tone.key).into_any_element()
                                } else {
                                    self.emoji_picture(&option.emoji, 22.0, cx)
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_size(px(15.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(tone.ink).child(SharedString::from(option.title.clone())))
                                .when(!option.description.is_empty(), |d| {
                                    d.child(div().mt(px(6.0)).text_size(px(13.0)).text_color(tone.tertiary()).child(SharedString::from(option.description.clone())))
                                }),
                        )
                        .child(
                            div()
                                .mt(px(2.0))
                                .size(px(20.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .when(single, |d| d.rounded_full())
                                .when(!single, |d| d.rounded(px(6.0)))
                                .border_1()
                                .when(checked, |d| d.border_color(tone.secondary()).bg(tone.secondary()))
                                .when(!checked, |d| d.border_color(tone.key).bg(tone.inset()))
                                .children(checked.then(|| icon("icons/lucide-check.svg", 14.0, tone.bg))),
                        ),
                );
            }
            questions = questions.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .size(px(34.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(12.0))
                                    .bg(Theme::surface_inset())
                                    .text_size(px(12.0))
                                    .font(crate::theme::inter(FontWeight::BOLD))
                                    .text_color(Theme::text_secondary())
                                    .child(format!("{:02}", index + 1)),
                            )
                            .child(
                                div()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(div().text_size(px(16.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child(SharedString::from(prompt.title.clone())))
                                            .children(prompt.required.then(|| {
                                                div()
                                                    .px(px(6.0))
                                                    .py(px(2.0))
                                                    .rounded(px(4.0))
                                                    .bg(alpha(tw::amber_500(), 0.1))
                                                    .text_size(px(10.0))
                                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                                    .text_color(tw::amber_500())
                                                    .child(tr("orientation.required"))
                                            })),
                                    )
                                    .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr(if prompt.single_select { "orientation.singleHint" } else { "orientation.multipleHint" }))),
                            ),
                    )
                    .child(grid),
            );
        }
        if config.prompts.is_empty() {
            questions = questions.child(
                div()
                    .py(px(40.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .mb(px(12.0))
                            .size(px(48.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(12.0))
                            .bg(alpha(Theme::surface_inset(), 0.4))
                            .child(icon("icons/solar-question-circle-bold-duotone.svg", 24.0, Theme::text_muted())),
                    )
                    .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(tr("orientation.noQuestions"))),
            );
        }

        // the channels tab: every channel as a followable card (read-only here)
        let search = v.j.search.clone();
        let hidden = v.j.hidden.clone();
        let selected = v.j.selected.clone();
        let mut visible: Vec<String> = config.default_channel_ids.clone();
        for prompt in &config.prompts {
            let chosen = answers.get(&prompt.id).cloned().unwrap_or_default();
            for option in prompt.options.iter().filter(|o| chosen.contains(&o.id)) {
                visible.extend(option.channel_ids.iter().cloned());
            }
        }
        visible.extend(selected);
        visible.retain(|id| !hidden.contains(id));
        let search_input = match search {
            Some(input) => input,
            None => {
                let input = cx.new(|cx| crate::input::TextInput::new(tr("orientation.search"), false, cx).with_text_size(14.0));
                cx.subscribe(&input, |_, _, _: &Edited, cx| cx.notify()).detach();
                if let Some(j) = self.journey_state_of(v.preview) {
                    j.search = Some(input.clone());
                }
                input
            }
        };
        let term = search_input.read(cx).text().trim().to_lowercase();
        let mut grid = div().w_full().grid().grid_cols(2).gap(px(10.0));
        let rows: Vec<&(String, String, String)> = channels
            .iter()
            .filter(|c| c.1.to_lowercase().contains(&term) && !(guide.enabled && guide.resource_channel_ids.contains(&c.0)))
            .collect();
        for channel in &rows {
            let on = visible.contains(&channel.0);
            let id = channel.0.clone();
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("ss-preview-channel-{}", channel.0)))
                    .min_w_0()
                    .p(px(15.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(if on { Theme::text_secondary() } else { Theme::border_default() })
                    .bg(if on { Theme::accent_subtle() } else { Theme::surface_raised() })
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(o) = this.journey_state() {
                            let p = &mut *o;
                            if on {
                                p.hidden.push(id.clone());
                                p.selected.retain(|i| i != &id);
                            } else {
                                p.hidden.retain(|i| i != &id);
                                if !p.selected.contains(&id) {
                                    p.selected.push(id.clone());
                                }
                            }
                            cx.notify();
                        }
                    }))
                    .child(icon(
                        if channel.2 == "voice" { "icons/solar-volume-loud-bold-duotone.svg" } else { "icons/solar-hashtag-bold-duotone.svg" },
                        16.0,
                        Theme::text_tertiary(),
                    ))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(14.0)).text_color(Theme::text_primary()).child(SharedString::from(channel.1.clone())))
                    .child(Self::indicator(on, false, Theme::text_secondary(), Theme::surface_raised())),
            );
        }
        let channels_tab = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(crate::ui::Field::new("ss-preview-search", &search_input).icon("icons/solar-magnifer-linear.svg").box_height(44.0))
            .child(if rows.is_empty() {
                div().py(px(32.0)).text_center().text_size(px(14.0)).text_color(Theme::text_muted()).child(tr("orientation.noChannels")).into_any_element()
            } else {
                grid.into_any_element()
            });

        let tabs: Vec<(usize, &str, &'static str)> = [
            Some((0, tr("orientation.customize"), "icons/solar-tuning-2-bold-duotone.svg")),
            Some((1, tr("orientation.browse"), "icons/solar-hashtag-bold-duotone.svg")),
            guide.enabled.then(|| (2, tr("orientation.guide"), "icons/solar-book-bookmark-bold-duotone.svg")),
        ]
        .into_iter()
        .flatten()
        .collect();
        let mut tab_row = div().mx(px(24.0)).mt(px(16.0)).p(px(5.0)).flex().gap(px(4.0)).rounded(px(16.0)).bg(alpha(Theme::surface_inset(), 0.3));
        for (id, label, path) in tabs {
            let active = tab == id;
            tab_row = tab_row.child(
                div()
                    .id(SharedString::from(format!("ss-preview-tab-{id}")))
                    .flex_1()
                    .min_w_0()
                    .px(px(12.0))
                    .py(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .rounded(px(12.0))
                    .cursor_pointer()
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .when(active, |d| d.bg(Theme::surface_raised()).text_color(Theme::text_primary()).shadow_sm())
                    .when(!active, |d| d.text_color(Theme::text_muted()).hover(|s| s.text_color(Theme::text_secondary())))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(o) = this.journey_state() {
                            o.tab = id;
                            cx.notify();
                        }
                    }))
                    .child(icon(path, 16.0, if active { Theme::text_primary() } else { Theme::text_muted() }))
                    .child(div().truncate().child(SharedString::from(label.to_owned()))),
            );
        }
        let content = match tab {
            0 => questions.into_any_element(),
            1 => channels_tab.into_any_element(),
            _ => guide_body.into_any_element(),
        };
        let close_view = cx.entity();
        let enter = div()
            .id("ss-preview-enter")
            .min_h(px(40.0))
            .min_w(px(128.0))
            .px(px(17.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.0))
            .bg(Theme::accent_primary())
            .text_size(px(14.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::on_accent_button())
            .cursor_pointer()
            .hover(|s| s.bg(Theme::accent_primary_hover()))
            .on_click(cx.listener(|this, _, _, cx| {
                this.journey_close(cx);
            }))
            .child(tr("orientation.enterServer"));
        let _ = (close_view, AMBER, color, ink);
        let view = cx.entity().downgrade();
        crate::ui::Dialog::new("ss-orientation-guide-preview")
            .priority(215)
            .max_width(768.0)
            .show_close(true)
            .on_dismiss(move |_, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.journey_close(cx);
                });
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .px(px(28.0))
                            .pt(px(26.0))
                            .pb(px(20.0))
                            .border_b_1()
                            .border_color(Theme::border_default())
                            .bg(mix(Theme::surface_overlay(), Theme::surface_raised(), 0.45))
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .size(px(48.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(16.0))
                                    .bg(Theme::surface_inset())
                                    .child(icon("icons/solar-compass-bold-duotone.svg", 24.0, Theme::text_secondary())),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .child(div().text_size(px(18.0)).line_height(px(24.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary()).child(tr("orientation.title")))
                                    .child(div().text_size(px(13.0)).text_color(Theme::text_tertiary()).child(tr("orientation.description"))),
                            ),
                    )
                    .child(tab_row)
                    .child(div().id("ss-preview-guide-content").px(px(28.0)).py(px(24.0)).max_h(px(460.0)).overflow_y_scroll().child(content))
                    .child(
                        div()
                            .px(px(28.0))
                            .py(px(16.0))
                            .flex()
                            .items_center()
                            .justify_end()
                            .border_t_1()
                            .border_color(Theme::border_default())
                            .bg(mix(Theme::surface_overlay(), Theme::surface_raised(), 0.35))
                            .child(enter),
                    ),
            )
            .into_any_element()
    }
}

// ---------------------------------------------------------------------------
// The journey of a member who still has to answer.
// ---------------------------------------------------------------------------

impl HomeView {
    /// The next screen; past the last one the member's answers are saved (the preview only moves on).
    pub(crate) fn journey_finish(&mut self, last_step: usize, cx: &mut Context<Self>) {
        if let Some(m) = self.member_journey.as_mut() {
            if m.j.step < last_step {
                m.j.step += 1;
                cx.notify();
            } else if m.dismissible {
                // looking around as a member: no answer is sent
                if m.config.guide.enabled {
                    m.j.guide = true;
                    m.j.tab = 2;
                    cx.notify();
                } else {
                    self.journey_close(cx);
                }
            } else {
                self.member_journey_save(cx);
            }
            return;
        }
        self.ss_orientation_journey_finish(last_step, cx);
    }

    pub(crate) fn member_journey_view(&self) -> Option<JourneyView> {
        let m = self.member_journey.as_ref()?;
        let guild = self.data().and_then(|d| d.guilds.iter().find(|g| g.id == m.guild))?;
        Some(JourneyView {
            preview: m.dismissible,
            name: guild.name.clone(),
            icon_url: guild.avatar_url.clone().filter(|u| !u.is_empty()),
            config: m.config.clone(),
            j: m.j.clone(),
            roles: self
                .stores
                .guild_roles
                .get(&m.guild)
                .map(|roles| {
                    roles
                        .iter()
                        .map(|(id, role)| (id.clone(), role["name"].as_str().unwrap_or_default().to_owned(), role["color"].as_i64().unwrap_or(0)))
                        .collect()
                })
                .unwrap_or_default(),
            channels: self
                .known_channels(&m.guild)
                .unwrap_or_default()
                .iter()
                .flat_map(|c| c.channels.iter())
                .map(|c| (c.id.clone(), c.name.clone(), c.channel_type.clone()))
                .collect(),
            authors: m.author.iter().map(|a| (m.config.guide.welcome_author_id.clone(), a.0.clone())).collect(),
            me_name: self.data().map(|d| d.me.display_name.clone().unwrap_or_else(|| d.me.username.clone())).unwrap_or_default(),
            load: m.load.clone(),
        })
    }

    /// A server whose onboarding the member has not completed opens the journey once (React `needs_onboarding`).
    pub(crate) fn maybe_open_member_journey(&mut self, cx: &mut Context<Self>) {
        if self.member_journey.is_some() || self.settings.is_some() || self.server_settings.is_some() {
            return;
        }
        let crate::navigation::Route::Guild(guild, _) = self.active_route() else { return };
        if self.journey_attempted.contains(&guild) {
            return;
        }
        let needs = self.stores.onboarding.get(&guild).is_some_and(|summary| summary["needs_onboarding"] == true && summary["enabled"] != false);
        if !needs {
            return;
        }
        self.journey_attempted.insert(guild.clone());
        self.member_journey = Some(MemberJourney {
            load: Load::Loading,
            guild: guild.clone(),
            config: OnboardingConfig::default(),
            revision: 0,
            version: 0,
            j: Journey::default(),
            saving: false,
            author: None,
            dismissible: false,
        });
        cx.notify();
        self.member_journey_fetch(guild, cx);
    }

    /// `load(guildId, force)`: the data of the journey; a failure leaves the screen with a retry.
    fn member_journey_fetch(&mut self, guild: String, cx: &mut Context<Self>) {
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::onboarding::get_onboarding(&api, &target),
            move |this, result, cx| {
                // the screen was closed (or another server took over) while the request ran
                if this.member_journey.as_ref().is_none_or(|m| m.guild != guild || m.load == Load::Ready) {
                    return;
                }
                let data = match result {
                    Ok(data) => data,
                    Err(error) => {
                        if let Some(m) = this.member_journey.as_mut() {
                            m.load = Load::Failed(if error.message.trim().is_empty() { crate::i18n::tr("orientation.unavailable").to_owned() } else { error.message.clone() });
                        }
                        cx.notify();
                        return;
                    }
                };
                this.stores.onboarding_details.insert(guild.clone(), data.clone());
                if !data.needs_onboarding || !data.config.enabled {
                    this.member_journey = None;
                    cx.notify();
                    return;
                }
                let welcome_author = data.config.guide.welcome_author_id.clone();
                let guide_on = data.config.guide.enabled;
                let mut j = Journey::default();
                j.answers = data
                    .config
                    .prompts
                    .iter()
                    .map(|p| (p.id.clone(), data.state.answers.get(&p.id).cloned().unwrap_or_default().into_iter().filter(|id| p.options.iter().any(|o| &o.id == id)).collect()))
                    .collect();
                j.selected = data.state.custom_channel_ids.clone().unwrap_or_default();
                j.hidden = data.state.hidden_channel_ids.clone().unwrap_or_default();
                this.member_journey = Some(MemberJourney {
                    load: Load::Ready,
                    guild: guild.clone(),
                    config: data.config.clone(),
                    revision: data.state.revision,
                    version: data.version,
                    j,
                    saving: false,
                    author: None,
                    dismissible: false,
                });
                if guide_on && !welcome_author.is_empty() {
                    let target = guild.clone();
                    this.run_in_background(
                        move |api| crate::rest::guilds::get_guild_member_detail(&api, &target, &welcome_author, None),
                        move |this, result, cx| {
                            if let (Ok(member), Some(m)) = (result, this.member_journey.as_mut()) {
                                m.author = Some((member.display_name.filter(|n| !n.is_empty()).unwrap_or(member.username), member.avatar_url));
                                cx.notify();
                            }
                        },
                        cx,
                    );
                }
                cx.notify();
            },
            cx,
        );
    }

    /// `orientation.retry`.
    fn member_journey_retry(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.member_journey.as_mut().filter(|m| matches!(m.load, Load::Failed(_))) else { return };
        m.load = Load::Loading;
        let guild = m.guild.clone();
        cx.notify();
        self.member_journey_fetch(guild, cx);
    }

    fn member_journey_save(&mut self, cx: &mut Context<Self>) {
        use crate::rest::onboarding::RespondOnboardingData;
        let Some(m) = self.member_journey.as_mut().filter(|m| !m.saving) else { return };
        m.saving = true;
        let guild = m.guild.clone();
        let guide_on = m.config.guide.enabled;
        // `chosenRoleIds`: the roles that the chosen answers give
        let roles_given = m.config.prompts.iter().any(|prompt| {
            prompt.options.iter().any(|option| !option.role_ids.is_empty() && m.j.answers.get(&prompt.id).is_some_and(|chosen| chosen.contains(&option.id)))
        });
        let payload = RespondOnboardingData {
            hidden_channel_ids: Some(m.j.hidden.clone()),
            member_revision: m.revision,
            version: m.version,
            answers: m.j.answers.clone(),
            channel_ids: m.j.selected.clone(),
            completed_task_ids: Vec::new(),
            complete: true,
        };
        cx.notify();
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::onboarding::respond_onboarding(&api, &target, &payload),
            move |this, result, cx| match result {
                Ok(row) => {
                    if let Some(data) = this.stores.onboarding_details.get_mut(&guild) {
                        data.state = row.state.clone();
                        data.needs_onboarding = false;
                    }
                    let summary = this.stores.onboarding.entry(guild.clone()).or_insert_with(|| serde_json::json!({}));
                    summary["needs_onboarding"] = serde_json::Value::Bool(false);
                    summary["channel_ids"] = serde_json::json!(row.state.channel_ids);
                    summary["hidden_channel_ids"] = serde_json::json!(row.state.hidden_channel_ids);
                    summary["customized"] = serde_json::json!(row.state.customized);
                    summary["completed_at"] = serde_json::json!(row.state.completed_at);
                    this.channel_sync.mark_stale(&guild);
                    if let Some(index) = this.server.as_ref().map(|s| s.guild).filter(|_| this.channel_sidebar_guild().as_deref() == Some(guild.as_str())) {
                        this.show_guild_channels(index, crate::guild_channels::Trigger::Event { revalidate: true }, cx);
                    }
                    if roles_given {
                        this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("orientation.rolesAssigned"), "", cx);
                    }
                    this.member_journey = None;
                    if guide_on {
                        this.open_sidebar_orientation(true, true, cx);
                    }
                    cx.notify();
                }
                Err(error) => {
                    if let Some(m) = this.member_journey.as_mut() {
                        m.saving = false;
                    }
                    let text = if error.message.trim().is_empty() { crate::i18n::tr("orientation.saveFailed").to_owned() } else { error.message.clone() };
                    this.toast(crate::auth::ToastKind::Error, &text, "", cx);
                    cx.notify();
                }
            },
            cx,
        );
    }
}
