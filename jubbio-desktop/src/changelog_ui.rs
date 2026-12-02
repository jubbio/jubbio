//! `ChangelogModal.tsx` + `changelog/ChangelogTimeline.tsx` + `changelogStore.ts`: the release notes shown
//! once after an update (latest release as a timeline, "Don't show again", Close), and the timeline the
//! settings' "What's new" page reuses for the release history.
use crate::{
    home::HomeView,
    rest::changelog::{ChangelogEntryData, ChangelogSlideData, ChangelogSlideDataType},
    theme::{alpha, Theme},
    ui::{Checkbox, Dialog, ReleaseItem, ReleaseKind, ReleaseLabels, ReleaseTimeline},
};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, Rgba, SharedString, Window};

#[derive(Default)]
pub(crate) struct ChangelogState {
    current: i64,
    last_seen: i64,
    open: bool,
    entry: Option<ChangelogEntryData>,
    dont_show_again: bool,
}

/// `formatChangelogDate`: "30 Kas 2026".
pub(crate) fn changelog_date(stamp: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(stamp)
        .map(|date| crate::dates::date(&date.with_timezone(&chrono::Local), crate::dates::DateStyle::Medium))
        .unwrap_or_default()
}

/// `changelogMedia`: the first slide with a video, else the first with an image.
fn media_slide(entry: &ChangelogEntryData) -> Option<&ChangelogSlideData> {
    let has = |value: &Option<String>| value.as_deref().is_some_and(|url| !url.is_empty());
    entry.slides.iter().find(|slide| has(&slide.video_url)).or_else(|| entry.slides.iter().find(|slide| has(&slide.image_url)))
}

fn text(size: f32, line: f32, color: Rgba, weight: FontWeight, content: impl Into<SharedString>) -> gpui::Div {
    div()
        .text_size(px(size))
        .line_height(px(line))
        .font(crate::theme::inter(weight))
        .text_color(color)
        .child(content.into())
}

impl HomeView {
    /// `ChangelogTimeline` from a release of the API, drawn by the kit's `ReleaseTimeline`: the hero slides are
    /// its intro, the first video (else the first image) its one media block, the other slides its items.
    pub(crate) fn changelog_timeline(&mut self, entry: &ChangelogEntryData, key: &str, cx: &mut Context<Self>) -> AnyElement {
        let tr = |key: &'static str| SharedString::from(crate::i18n::tr(key));
        let mut timeline = ReleaseTimeline::new(entry.title.clone(), changelog_date(&entry.published_at))
            .subtitle(entry.subtitle.clone().unwrap_or_default())
            .labels(ReleaseLabels { feature: tr("changelog.new"), improvement: tr("changelog.improved"), fix: tr("changelog.fixed") });
        for slide in &entry.slides {
            let kind = match slide.r#type {
                ChangelogSlideDataType::Hero => {
                    timeline = timeline.intro(slide.title.clone(), slide.description.clone());
                    continue;
                }
                ChangelogSlideDataType::Feature => ReleaseKind::Feature,
                ChangelogSlideDataType::Improvement => ReleaseKind::Improvement,
                ChangelogSlideDataType::Fix => ReleaseKind::Fix,
                ChangelogSlideDataType::Other => continue,
            };
            timeline = timeline.item(ReleaseItem::new(kind, slide.title.clone()).description(slide.description.clone()));
        }
        if let Some(slide) = media_slide(entry) {
            let video = slide
                .video_url
                .as_deref()
                .filter(|src| reqwest::Url::parse(src).is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some()))
                .map(|src| format!("chat-changelog:{src}"));
            if let Some(video) = video {
                timeline = timeline.media(
                    gpui::canvas(|_, _, _| (), move |bounds, _, window, cx| crate::video::place_chat_media(window, cx, &video, bounds))
                        .absolute()
                        .inset_0(),
                );
            } else if let Some(url) = slide.image_url.as_deref().filter(|u| !u.is_empty()) {
                if let Some(picture) = self.images.get_cover_playing(url, 1184, 592, true, cx) {
                    timeline = timeline.media(
                        crate::media::picture(picture, format!("{key}-media"))
                            .size_full()
                            .rounded(px(12.0))
                            .object_fit(gpui::ObjectFit::Cover),
                    );
                }
            }
        }
        timeline.into_any_element()
    }
}

impl HomeView {
    /// The automatic notes are wanted: the web's `changelog_auto_open !== false` (settings are part of `me`).
    fn changelog_auto_open(&self) -> bool {
        self.data().is_none_or(|data| data.me.settings["changelog_auto_open"].as_bool() != Some(false))
    }

    pub(crate) fn changelog_open(&self) -> bool {
        self.changelog_auto_open()
            && self.changelog.as_ref().is_some_and(|state| {
                state.open && state.entry.as_ref().is_some_and(|entry| !entry.slides.is_empty())
            })
    }

    /// READY (`changelog.current_version` / `last_seen_version`) and the `changelog_updated` event.
    pub(crate) fn changelog_versions(&mut self, current: i64, last_seen: Option<i64>, cx: &mut Context<Self>) {
        let state = self.changelog.get_or_insert_with(Default::default);
        state.current = current;
        if let Some(last_seen) = last_seen {
            state.last_seen = last_seen;
        }
        if state.last_seen < state.current {
            state.open = true;
            let generation = self.realtime.generation;
            self.run_in_background(
                |api| crate::rest::changelog::fetch_latest_changelog(&api),
                move |this, result, cx| {
                    if this.realtime.generation != generation {
                        return;
                    }
                    if let (Ok(response), Some(state)) = (result, this.changelog.as_mut()) {
                        if response.entry.is_object() {
                            state.entry = serde_json::from_value(response.entry).ok();
                        }
                    }
                    cx.notify();
                },
                cx,
            );
        }
        cx.notify();
    }

    pub(crate) fn changelog_event(&mut self, kind: &str, data: &serde_json::Value, cx: &mut Context<Self>) -> bool {
        if kind != "changelog_updated" {
            return false;
        }
        if let Some(current) = data["current_version"].as_i64().filter(|v| *v > 0) {
            self.changelog_versions(current, None, cx);
        }
        true
    }

    /// `handleClose`: closes, marks the version seen and tells the server; "Don't show again" also turns the
    /// automatic notes off in the user settings.
    pub(crate) fn close_changelog(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.changelog.as_mut().filter(|s| s.open) else { return false };
        state.open = false;
        state.last_seen = state.current;
        if std::mem::take(&mut state.dont_show_again) {
            self.set_changelog_auto_open(false, cx);
        }
        self.run_in_background(
            |api| crate::rest::changelog::dismiss_changelog(&api).map(|_| ()),
            |_, _, _| {},
            cx,
        );
        cx.notify();
        true
    }

    /// Saves `changelog_auto_open` (shown at once; restored if the server refuses).
    pub(crate) fn set_changelog_auto_open(&mut self, value: bool, cx: &mut Context<Self>) {
        fn apply(this: &mut HomeView, value: bool) {
            if let Some(data) = this.data_mut() {
                if !data.me.settings.is_object() {
                    data.me.settings = serde_json::json!({});
                }
                data.me.settings["changelog_auto_open"] = serde_json::Value::Bool(value);
            }
        }
        apply(self, value);
        cx.notify();
        self.run_in_background(
            move |api| {
                crate::rest::settings::update_settings(
                    &api,
                    &crate::rest::settings_model::UserSettingsPatch {
                        changelog_auto_open: Some(value),
                        ..Default::default()
                    },
                    Some(&crate::rest::settings::SettingsAPIUpdateSettingsOptions { silent: Some(true) }),
                )
                .map(|_| ())
            },
            move |this, result, cx| {
                if result.is_err() {
                    apply(this, !value);
                    cx.notify();
                }
            },
            cx,
        );
    }

    pub(crate) fn changelog_layer(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.changelog_open() {
            return None;
        }
        let state = self.changelog.as_ref()?;
        let entry = state.entry.clone()?;
        let dont_show_again = state.dont_show_again;
        let tr = crate::i18n::tr;
        let timeline = self.changelog_timeline(&entry, "changelog-latest", cx);
        let max_height = window.viewport_size().height * 0.85;

        let header = div().px(px(24.0)).pt(px(24.0)).pb(px(16.0)).child(text(
            24.0,
            32.0,
            Theme::text_primary(),
            FontWeight::BOLD,
            tr("changelog.releaseNotes"),
        ));
        let body = div()
            .id("changelog-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(24.0))
            .pb(px(8.0))
            .child(timeline);
        let footer = div()
            .px(px(24.0))
            .py(px(20.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .id("changelog-dont-show")
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.changelog.as_mut() {
                            state.dont_show_again = !state.dont_show_again;
                        }
                        cx.notify();
                    }))
                    .child(Checkbox::new("changelog-dont-show-box", dont_show_again))
                    .child(text(14.0, 20.0, Theme::text_tertiary(), FontWeight::NORMAL, tr("changelog.dontShowAgain"))),
            )
            .child(
                div()
                    .id("changelog-close")
                    .ml_auto()
                    .h(px(36.0))
                    .px(px(20.0))
                    .flex()
                    .items_center()
                    .rounded(px(12.0))
                    .bg(Theme::accent_primary())
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(Theme::accent_primary(), 0.9)))
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::on_accent_button())
                    .child(tr("changelog.close"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_changelog(cx);
                    })),
            );

        let close = cx.entity();
        Some(
            Dialog::new("changelog")
                .priority(235)
                .max_width(640.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.close_changelog(cx);
                    })
                })
                .child(div().w_full().max_h(max_height).flex().flex_col().child(header).child(body).child(footer))
                .into_any_element(),
        )
    }
}
