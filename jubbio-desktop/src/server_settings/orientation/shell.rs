//! `OnboardingEditor.tsx`: the flow overview, the four steps, the step footer.
use super::art::{art, Art};
use super::chrome::*;
use super::view::valid_color;
use super::*;
use crate::i18n::tr;
use crate::theme::tw;

fn t_count(key: &str, args: &[(&str, &str)]) -> String {
    crate::i18n::format(key, args)
}

impl HomeView {
    pub(crate) fn ss_orientation(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.ss_orientation_allowed() {
            return div()
                .py(px(64.0))
                .text_center()
                .text_size(px(14.0))
                .text_color(Theme::text_muted())
                .child(tr("serverSettings.noPermission"))
                .into_any_element();
        }
        if self.server_settings.as_ref().is_some_and(|s| s.orientation.is_none()) {
            self.ss_orientation_load(cx);
        }
        let o = self.server_settings.as_ref().unwrap().orientation.as_ref().unwrap();
        if !o.loaded {
            return div()
                .py(px(64.0))
                .flex()
                .justify_center()
                .child(crate::ui::spinner("ss-orientation-load", 32.0, Theme::accent_primary()))
                .into_any_element();
        }
        if o.baseline.is_empty() {
            return div()
                .min_h(px(256.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .text_center()
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(Theme::text_muted())
                        .child(o.error.clone().unwrap_or_else(|| tr("orientation.unavailable").to_owned())),
                )
                .child(
                    secondary_button("ss-orientation-retry", None, tr("orientation.retry"), false)
                        .on_click(cx.listener(|this, _, _, cx| this.ss_orientation_load(cx))),
                )
                .into_any_element();
        }
        let (config, step, busy, error) = (o.config.clone(), o.step, o.busy, o.error.clone());
        let unpublished = serialized(&config) != o.published;
        let published_enabled = serde_json::from_str::<serde_json::Value>(&o.published)
            .ok()
            .is_some_and(|v| v["enabled"].as_bool().unwrap_or(false));
        let known = self.ss_orientation_channels().into_iter().map(|c| c.0).collect::<Vec<_>>();
        let issues = setup_issues(&config, o.blocks.as_ref(), &known);
        let dirty = self.ss_orientation_dirty();
        let step_ready = |index: usize| !issues.iter().any(|i| i.0 == index);

        // ---- flow overview ----
        let flow: [(&'static str, String, String, bool); 4] = [
            ("icons/solar-login-3-bold-duotone.svg", tr("orientation.stepDefaultsTitle").to_owned(), tr("orientation.flowJoinDesc").to_owned(), step_ready(0)),
            ("icons/solar-question-circle-bold-duotone.svg", tr("orientation.stepPostTitle").to_owned(), tr("orientation.flowQuestionsDesc").to_owned(), step_ready(1)),
            (
                "icons/solar-book-bookmark-bold-duotone.svg",
                format!("{} · {}", tr("orientation.guide"), tr("common.optional")),
                tr("orientation.flowGuideDesc").to_owned(),
                step_ready(2),
            ),
            ("icons/solar-upload-bold-duotone.svg", tr("orientation.publishTitle").to_owned(), tr("orientation.flowPublishDesc").to_owned(), !unpublished),
        ];
        let mut steps_row = div()
            .flex()
            .rounded(px(22.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised());
        for (index, (path, title, desc, ready)) in flow.iter().enumerate() {
            let tone = TONES[index];
            let active = index == step;
            steps_row = steps_row.child(
                div()
                    .id(SharedString::from(format!("ss-orientation-step-{index}")))
                    .flex_1()
                    .min_w_0()
                    .p(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .cursor_pointer()
                    .when(index == 0, |d| d.rounded_l(px(21.0)))
                    .when(index == 3, |d| d.rounded_r(px(21.0)))
                    .bg(if active { tone.inset() } else { tone.bg })
                    .hover(move |s| s.bg(if active { tone.inset() } else { tone.overlay() }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(o) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
                            o.step = index;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .size(px(40.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(13.0))
                                    .bg(tone.inset())
                                    .child(icon(path, 16.0, tone.secondary())),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .line_height(px(16.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(tone.muted())
                                    .child((index + 1).to_string()),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .rounded_full()
                                    .bg(if *ready { tone.inset() } else { alpha(tone.inset(), 0.5) })
                                    .text_size(px(10.0))
                                    .line_height(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(if *ready { tone.secondary() } else { tone.muted() })
                                    .child(icon(
                                        if *ready { "icons/solar-check-circle-bold.svg" } else { "icons/solar-clock-circle-linear.svg" },
                                        12.0,
                                        if *ready { tone.secondary() } else { tone.muted() },
                                    ))
                                    .child(tr(if *ready { "orientation.statusReady" } else { "orientation.statusTodo" })),
                            ),
                    )
                    .child(
                        div()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(tone.secondary())
                                    .child(SharedString::from(title.clone())),
                            )
                            .child(
                                div()
                                    .mt(px(2.0))
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(tone.muted())
                                    .child(SharedString::from(desc.clone())),
                            ),
                    ),
            );
        }
        let flow_header = div()
            .px(px(28.0))
            .py(px(26.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(24.0))
            .rounded(px(22.0))
            .border_1()
            .border_color(Blue::BORDER)
            .bg(Blue::RAISED)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(23.0))
                            .line_height(px(29.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Blue::PRIMARY)
                            .child(tr("orientation.heroTitle")),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .max_w(px(480.0))
                            .text_size(px(14.0))
                            .line_height(px(22.0))
                            .text_color(Blue::MUTED)
                            .child(tr("orientation.heroDesc")),
                    ),
            )
            .child(art(Art::Journey, 150.0, true));
        let overview = div().flex().flex_col().gap(px(14.0)).child(flow_header).child(steps_row);

        // ---- the steps ----
        let body = match step {
            0 => self.orientation_step_defaults(&config, window, cx),
            1 => self.orientation_step_questions(&config, cx),
            2 => self.orientation_step_guide(&config, cx),
            _ => self.orientation_step_publish(&config, &issues, unpublished, published_enabled, dirty, busy, cx),
        };

        // ---- footer ----
        let last = step >= 3;
        let footer = div()
            .px(px(22.0))
            .py(px(18.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .rounded(px(22.0))
            .border_1()
            .border_color(Blue::BORDER)
            .bg(Blue::RAISED)
            .child(
                div()
                    .id("ss-orientation-prev")
                    .min_h(px(40.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(Blue::BORDER)
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Blue::SECONDARY)
                    .when(step == 0, |d| d.opacity(0.4).cursor_not_allowed())
                    .when(step > 0, |d| {
                        d.cursor_pointer().hover(|s| s.bg(Blue::OVERLAY)).on_click(cx.listener(|this, _, _, cx| {
                            if let Some(o) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
                                o.step = o.step.saturating_sub(1);
                                cx.notify();
                            }
                        }))
                    })
                    .child(icon("icons/solar-alt-arrow-left-linear.svg", 16.0, Blue::SECONDARY))
                    .child(tr("orientation.previous")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(9.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(14.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Blue::SECONDARY)
                            .child(t_count("orientation.stepOf", &[("current", &(step + 1).to_string()), ("total", "4")])),
                    )
                    .child(div().flex().gap(px(5.0)).children((0..4).map(|index| {
                        div()
                            .h(px(4.0))
                            .w(px(if index == step { 36.0 } else { 24.0 }))
                            .rounded_full()
                            .bg(if index == step {
                                Blue::SECONDARY
                            } else if index < step {
                                mix(Blue::SECONDARY, Blue::INSET, 0.45)
                            } else {
                                Blue::INSET
                            })
                    }))),
            )
            .child(
                primary_button(
                    "ss-orientation-next",
                    tr(if last { "orientation.preview" } else { "orientation.next" }),
                    None,
                    Some(if last { "icons/solar-eye-bold-duotone.svg" } else { "icons/solar-alt-arrow-right-linear.svg" }),
                    false,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let last = this.server_settings.as_ref().and_then(|s| s.orientation.as_ref()).is_some_and(|o| o.step >= 3);
                    if last {
                        this.ss_orientation_open_preview(cx);
                    } else if let Some(o) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
                        o.step += 1;
                        cx.notify();
                    }
                })),
            );

        // like the other tabs: the page is as wide as the settings content (children then stretch)
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .child(overview)
            .when_some(error, |d, error| {
                d.child(
                    div()
                        .p(px(12.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(alpha(tw::amber_500(), 0.3))
                        .bg(alpha(tw::amber_500(), 0.1))
                        .text_size(px(14.0))
                        .text_color(tw::amber_500())
                        .child(error),
                )
            })
            .child(body)
            .child(footer)
            .children(self.ss_orientation_accent_picker(cx))
            .into_any_element()
    }

    // ---- step 1 ----
    fn orientation_step_defaults(&mut self, c: &OnboardingConfig, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.ss_orientation_saving();
        let accent = c.accent_color.clone().filter(|v| valid_color(v).is_some()).unwrap_or_else(|| "#78e609".to_owned());
        let accent_rgb = gpui::rgb(valid_color(&accent).unwrap_or(0x78e609));
        let input = self.ss_orientation_input(
            "accent".into(),
            &accent,
            7,
            false,
            |c, text| {
                if valid_color(&text).is_some() {
                    c.accent_color = Some(text);
                }
            },
            cx,
        );
        let _ = input;
        // `.themePreview`: a radial glow of the colour, a title and the call-to-action in the colour
        let luminance = {
            let lin = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            lin(accent_rgb.r) * 0.2126 + lin(accent_rgb.g) * 0.7152 + lin(accent_rgb.b) * 0.0722
        };
        let ink = if luminance > 0.179 { gpui::rgb(0x000000) } else { gpui::rgb(0xffffff) };
        let theme_preview = div()
            .mt(px(18.0))
            .min_h(px(150.0))
            .p(px(24.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(14.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(gpui::linear_gradient(
                180.0,
                gpui::linear_color_stop(Theme::surface_base(), 0.0),
                gpui::linear_color_stop(mix(accent_rgb, Theme::surface_base(), 0.28), 1.0),
            ))
            .child(
                div()
                    .text_size(px(16.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(tr("orientation.screenCustomize")),
            )
            .child(
                div()
                    .px(px(22.0))
                    .py(px(9.0))
                    .rounded(px(10.0))
                    .bg(accent_rgb)
                    .text_size(px(13.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(ink)
                    .child(tr("orientation.getStarted")),
            );
        let accent_block = setup_block(false, false)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .child(block_heading(tr("orientation.accentColor"), Some(tr("orientation.accentColorDesc"))))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .id("ss-orientation-accent-swatch")
                                    .size(px(40.0))
                                    .flex_none()
                                    .rounded(px(10.0))
                                    .border_1()
                                    .border_color(Theme::border_default())
                                    .bg(accent_rgb)
                                    .cursor_pointer()
                                    .child(crate::ui::anchor::surface_probe("ss-orientation-accent-swatch"))
                                    .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                                        let color = this
                                            .server_settings
                                            .as_ref()
                                            .and_then(|s| s.orientation.as_ref())
                                            .and_then(|o| o.config.accent_color.clone())
                                            .and_then(|v| valid_color(&v))
                                            .unwrap_or(0x78e609);
                                        let (h, s, v) = crate::ui::rgb_to_hsv(((color >> 16 & 255) as f32 / 255.0, (color >> 8 & 255) as f32 / 255.0, (color & 255) as f32 / 255.0));
                                        if let Some(o) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
                                            o.accent_pick = Some((event.position(), (h, s, v), color));
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                div()
                                    .font_family("Consolas")
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(accent.to_uppercase())),
                            )
                            .when(c.accent_color.is_some(), |d| {
                                d.child(
                                    secondary_button("ss-orientation-accent-reset", None, tr("orientation.resetBrandColor"), busy).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.ss_orientation_change(|c| c.accent_color = None, cx);
                                            if let Some(o) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
                                                o.inputs.remove("accent");
                                            }
                                        }),
                                    ),
                                )
                            }),
                    ),
            )
            .child(theme_preview);

        let activation = setup_block(true, true).child(self.orientation_toggle_row(
            "ss-orientation-enabled",
            tr("orientation.enable"),
            Some(tr("orientation.enableDescription")),
            c.enabled,
            |c, v| c.enabled = v,
            cx,
        ));

        let advanced = c.mode != 0;
        let defaults_block = setup_block(false, false)
            .child(
                heading_row()
                    .child(block_heading(
                        tr("orientation.defaults"),
                        Some(tr(if advanced { "orientation.modeAdvancedDesc" } else { "orientation.modeStandardDesc" })),
                    ))
                    .child(
                        div()
                            .id("ss-orientation-mode-switch")
                            .flex_none()
                            .cursor_pointer()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_secondary())
                            .hover(|s| s.text_color(Theme::text_primary()))
                            .child(tr(if advanced { "orientation.switchToStandard" } else { "orientation.switchToAdvanced" }))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.ss_orientation_change(|c| c.mode = if c.mode == 0 { 1 } else { 0 }, cx);
                            })),
                    ),
            )
            .child(div().mt(px(16.0)).flex().flex_col().child(self.orientation_default_channels(c, window, cx)))
            .child(mode_note("icons/solar-info-circle-bold-duotone.svg", tr("orientation.modePermissionsNote").to_owned(), true));

        let pre_join = setup_block(false, false)
            .child(div().mb(px(16.0)).flex().flex_col().child(block_heading(tr("orientation.preJoinTitle"), Some(tr("orientation.preJoinDesc")))))
            .child(self.orientation_question_list(c, true, cx));

        editor_section()
            .child(section_header(
                1,
                "icons/solar-compass-bold-duotone.svg",
                tr("orientation.stepDefaultsTitle"),
                Some(tr("orientation.stepDefaultsDesc")),
                art(Art::Questions, 144.0, false),
            ))
            .child(setup_panel().child(activation).child(accent_block).child(defaults_block).child(pre_join))
            .into_any_element()
    }

    // ---- step 2 ----
    fn orientation_step_questions(&mut self, c: &OnboardingConfig, cx: &mut Context<Self>) -> AnyElement {
        editor_section()
            .child(section_header(
                2,
                "icons/solar-question-circle-bold-duotone.svg",
                tr("orientation.stepPostTitle"),
                Some(tr("orientation.stepPostDesc")),
                art(Art::Questions, 144.0, false),
            ))
            .child(
                setup_panel().child(
                    setup_block(true, false)
                        .child(mode_note("icons/solar-shield-user-bold-duotone.svg", tr("orientation.rolesInfo").to_owned(), true).mt(px(0.0)))
                        .child(div().mt(px(16.0)).flex().flex_col().child(self.orientation_question_list(c, false, cx))),
                ),
            )
            .into_any_element()
    }

    // ---- step 3 ----
    fn orientation_step_guide(&mut self, c: &OnboardingConfig, cx: &mut Context<Self>) -> AnyElement {
        editor_section()
            .child(section_header(
                3,
                "icons/solar-book-bookmark-bold-duotone.svg",
                tr("orientation.guide"),
                Some(tr("orientation.enableGuideDescription")),
                art(Art::Guide, 144.0, false),
            ))
            .child(self.orientation_guide(c, cx))
            .into_any_element()
    }

    // ---- step 4 ----
    #[allow(clippy::too_many_arguments)]
    fn orientation_step_publish(
        &mut self,
        c: &OnboardingConfig,
        issues: &[(usize, &'static str)],
        unpublished: bool,
        published_enabled: bool,
        dirty: bool,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let blocks = self.server_settings.as_ref().and_then(|s| s.orientation.as_ref()).and_then(|o| o.blocks.clone());
        let channels = self.ss_orientation_channels();
        let pre_join = c.prompts.iter().filter(|p| p.in_onboarding).count();
        let post_join = c.prompts.len() - pre_join;
        // public channels nobody is pointed to
        let chat_channels: Vec<&(String, String, String)> = match &blocks {
            Some(b) => channels.iter().filter(|c| !b.contains_key(&c.0) && matches!(c.2.as_str(), "text" | "announcement" | "forum")).collect(),
            None => Vec::new(),
        };
        let reachable: std::collections::HashSet<&String> = c
            .default_channel_ids
            .iter()
            .chain(c.prompts.iter().flat_map(|p| p.options.iter().flat_map(|o| o.channel_ids.iter())))
            .collect();
        let uncovered = chat_channels.iter().filter(|c| !reachable.contains(&c.0)).count();
        let has_issue = |step: usize| issues.iter().find(|i| i.0 == step).map(|i| i.1);
        // (step, icon, title, desc, status)
        let rows: Vec<(usize, &'static str, String, String, &'static str)> = vec![
            (
                0,
                "icons/solar-hashtag-bold-duotone.svg",
                tr("orientation.stepDefaultsTitle").to_owned(),
                t_count(
                    "orientation.reviewDefaultsDesc",
                    &[("channels", &c.default_channel_ids.len().to_string()), ("questions", &pre_join.to_string())],
                ),
                if has_issue(0).is_some() { "required" } else { "ok" },
            ),
            (
                1,
                "icons/solar-question-circle-bold-duotone.svg",
                tr("orientation.stepPostTitle").to_owned(),
                if chat_channels.is_empty() {
                    t_count("orientation.reviewPostCount", &[("questions", &post_join.to_string())])
                } else {
                    t_count(
                        "orientation.reviewPostDesc",
                        &[
                            ("total", &chat_channels.len().to_string()),
                            ("covered", &(chat_channels.len() - uncovered).to_string()),
                            ("questions", &post_join.to_string()),
                        ],
                    )
                },
                if has_issue(1).is_some() {
                    "required"
                } else if uncovered > 0 {
                    "warn"
                } else {
                    "ok"
                },
            ),
            (
                2,
                "icons/solar-book-bookmark-bold-duotone.svg",
                tr("orientation.guide").to_owned(),
                tr(if !c.guide.enabled {
                    "orientation.reviewGuideOff"
                } else {
                    has_issue(2).unwrap_or("orientation.reviewGuideOk")
                })
                .to_owned(),
                if !c.guide.enabled {
                    "off"
                } else if has_issue(2).is_some() {
                    "required"
                } else {
                    "ok"
                },
            ),
        ];
        let live = !(unpublished || !issues.is_empty());
        let status = setup_block(true, false)
            .flex_row()
            .items_center()
            .gap(px(14.0))
            .child(
                div()
                    .size(px(40.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(13.0))
                    .bg(Theme::surface_inset())
                    .child(icon(
                        if live { "icons/solar-check-circle-bold-duotone.svg" } else { "icons/solar-danger-circle-bold-duotone.svg" },
                        20.0,
                        if live { Theme::text_secondary() } else { AMBER },
                    )),
            )
            .child(div().flex_1().min_w_0().child(block_heading(
                tr(if !issues.is_empty() {
                    "orientation.reviewNotReadyTitle"
                } else if unpublished {
                    "orientation.reviewReadyTitle"
                } else {
                    "orientation.upToDate"
                }),
                Some(tr(if !issues.is_empty() {
                    "orientation.reviewNotReadyDesc"
                } else if unpublished {
                    "orientation.reviewReadyDesc"
                } else {
                    "orientation.publishDesc"
                })),
            )))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .flex_none()
                    .gap(px(8.0))
                    .child(
                        secondary_button("ss-orientation-preview-open", Some("icons/solar-eye-bold-duotone.svg"), tr("orientation.preview"), false)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.ss_orientation_open_preview(cx);
                            })),
                    )
                    .child({
                        let disabled = busy || !issues.is_empty() || (!unpublished && !dirty);
                        let button = primary_button(
                            "ss-orientation-publish",
                            tr(if published_enabled { "orientation.publish" } else { "orientation.reviewEnable" }),
                            Some("icons/solar-upload-bold-duotone.svg"),
                            None,
                            disabled,
                        );
                        if disabled {
                            button
                        } else {
                            button.on_click(cx.listener(|this, _, _, cx| this.ss_orientation_save(true, cx)))
                        }
                    }),
            );
        let mut review = div().flex().flex_col();
        for (index, (step, path, title, desc, state)) in rows.iter().enumerate() {
            let (color, status_icon, label) = match *state {
                "ok" => (GREEN, "icons/solar-check-circle-bold.svg", "orientation.reviewOk"),
                "warn" => (AMBER, "icons/solar-danger-circle-bold.svg", "orientation.reviewWarn"),
                "required" => (RED, "icons/solar-danger-circle-bold.svg", "orientation.reviewRequired"),
                _ => (Theme::text_muted(), "icons/solar-minus-circle-bold.svg", "orientation.reviewOff"),
            };
            let target = *step;
            review = review.child(
                div()
                    .py(px(14.0))
                    .flex()
                    .items_center()
                    .gap(px(14.0))
                    .when(index > 0, |d| d.border_t_1().border_color(Theme::border_subtle()))
                    .child(row_icon(path))
                    .child(div().flex_1().min_w_0().child(block_heading(title, Some(desc))))
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(color)
                            .child(icon(status_icon, 16.0, color))
                            .child(tr(label)),
                    )
                    .child(edit_button(SharedString::from(format!("ss-orientation-review-{step}")), tr("common.edit"), None).on_click(
                        cx.listener(move |this, _, _, cx| {
                            if let Some(o) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
                                o.step = target;
                                cx.notify();
                            }
                        }),
                    )),
            );
        }
        let mut panel = setup_panel().child(status).child(setup_block(false, false).child(review));
        if !issues.is_empty() {
            let mut list = div().flex().flex_col().gap(px(8.0));
            for (index, (step, key)) in issues.iter().enumerate() {
                let target = *step;
                list = list.child(
                    div()
                        .id(SharedString::from(format!("ss-orientation-issue-{index}")))
                        .w_full()
                        .px(px(14.0))
                        .py(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(Theme::surface_overlay())
                        .text_size(px(13.0))
                        .line_height(px(20.0))
                        .text_color(Theme::text_secondary())
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::surface_inset()).border_color(Theme::border_strong()).text_color(Theme::text_primary()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(o) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
                                o.step = target;
                                cx.notify();
                            }
                        }))
                        .child(icon("icons/solar-danger-circle-bold-duotone.svg", 16.0, tw::amber_500()))
                        .child(div().flex_1().min_w_0().child(tr(key)))
                        .child(icon("icons/solar-alt-arrow-right-linear.svg", 16.0, Theme::text_muted())),
                );
            }
            panel = panel.child(setup_block(false, false).child(list));
        }
        panel = panel
            .child(
                setup_block(false, false)
                    .child(
                        heading_row()
                            .child(block_heading(tr("orientation.tryFlow"), Some(tr("orientation.previewDesc"))))
                            .child(
                                secondary_button(
                                    "ss-orientation-try",
                                    Some("icons/solar-play-circle-bold-duotone.svg"),
                                    tr("orientation.tryFlow"),
                                    !published_enabled,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ss_orientation_try_as_member(cx);
                                })),
                            ),
                    )
                    .child(mode_note("icons/solar-info-circle-bold-duotone.svg", tr("orientation.tryFlowHint").to_owned(), true)),
            )
            .child(
                setup_block(false, false)
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(tr("orientation.whatsNewTitle")),
                    )
                    .child(
                        div()
                            .mt(px(10.0))
                            .pl(px(18.0))
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .text_size(px(13.0))
                            .line_height(px(21.0))
                            .text_color(Theme::text_secondary())
                            .child(format!("•  {}", tr("orientation.whatsNew1")))
                            .child(format!("•  {}", tr("orientation.whatsNew2"))),
                    ),
            );
        editor_section()
            .child(section_header(
                4,
                "icons/solar-upload-bold-duotone.svg",
                tr("orientation.publishTitle"),
                Some(tr("orientation.publishDesc")),
                art(Art::Publish, 144.0, false),
            ))
            .child(panel)
            .into_any_element()
    }

    /// `ToggleRow`: the whole row toggles.
    pub(super) fn orientation_toggle_row(
        &self,
        id: &str,
        title: &str,
        desc: Option<&str>,
        checked: bool,
        change: impl Fn(&mut OnboardingConfig, bool) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let busy = self.ss_orientation_saving();
        let change = std::rc::Rc::new(change);
        let row_change = change.clone();
        div()
            .id(SharedString::from(format!("{id}-row")))
            .py(px(4.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                let change = row_change.clone();
                this.ss_orientation_change(move |c| change(c, !checked), cx)
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(19.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(title.to_owned())),
                    )
                    .children(desc.map(|desc| {
                        div()
                            .mt(px(4.0))
                            .text_size(px(12.0))
                            .line_height(px(19.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(desc.to_owned()))
                    })),
            )
            .child(div().flex_none().child(Switch::new(SharedString::from(id.to_owned()), checked).disabled(busy).on_toggle(
                cx.listener(move |this, _, _, cx| {
                    let change = change.clone();
                    this.ss_orientation_change(move |c| change(c, !checked), cx)
                }),
            )))
            .into_any_element()
    }

    /// The colour picker popover of the accent swatch.
    fn ss_orientation_accent_picker(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (at, hsv, previous) = self.server_settings.as_ref()?.orientation.as_ref()?.accent_pick?;
        let input = self.ss_orientation_input("accent".into(), "", 7, false, |_, _| {}, cx);
        let view = cx.entity().downgrade();
        let close = view.clone();
        let position = crate::ui::anchor::bounds("ss-orientation-accent-swatch")
            .map(|b| gpui::point(b.left(), b.bottom() + px(6.0)))
            .unwrap_or_else(|| gpui::point(at.x - px(24.0), at.y + px(16.0)));
        let (r, g, b) = (((previous >> 16) & 255) as f32 / 255.0, ((previous >> 8) & 255) as f32 / 255.0, (previous & 255) as f32 / 255.0);
        Some(
            crate::ui::popover(position)
                .width(px(272.0))
                .on_dismiss(move |_, cx| {
                    let _ = close.update(cx, |this, cx| {
                        if let Some(o) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
                            o.accent_pick = None;
                            cx.notify();
                        }
                    });
                })
                .child(
                    div().p(px(12.0)).child(
                        crate::ui::ColorPicker::new("ss-orientation-accent-picker", hsv)
                            .previous(gpui::Rgba { r, g, b, a: 1.0 })
                            .width(248.0)
                            .hex(crate::ui::Field::new("ss-orientation-accent", &input).box_height(36.0))
                            .on_change(move |(h, s, v), _, cx| {
                                let hex = crate::ui::hsv_to_hex(h, s, v);
                                let _ = view.update(cx, |this, cx| {
                                    let text = hex.clone();
                                    this.ss_orientation_change(move |c| c.accent_color = Some(text), cx);
                                    let input = this
                                        .server_settings
                                        .as_mut()
                                        .and_then(|s| s.orientation.as_mut())
                                        .map(|o| {
                                            o.accent_pick = o.accent_pick.map(|(at, _, previous)| (at, (h, s, v), previous));
                                            o.inputs.get("accent").cloned()
                                        })
                                        .flatten();
                                    if let Some(input) = input {
                                        input.update(cx, |input, cx| input.set_text(&hex, cx));
                                    }
                                    cx.notify();
                                });
                            }),
                    ),
                )
                .into_any_element(),
        )
    }
}
