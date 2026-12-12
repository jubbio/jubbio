//! Shared ActivityCard: the same content, typography and natural height as React's card.
//! Each elapsed label schedules its own repaint while it is visible.
pub(crate) mod games;
mod model;
mod policy;
mod processes;
mod scanner;
pub(crate) mod settings;
use crate::home::HomeView;
use crate::theme::{alpha, tw, Theme, ThemeKind};
use crate::ui::icon;
use gpui::{div, img, prelude::*, px, AnyElement, App, Context, FontWeight, ObjectFit, SharedString, Window};
use model::elapsed_label;
pub(crate) use model::Activity;
use model::Listening;

#[derive(IntoElement)]
struct ElapsedActivity {
    surface: &'static str,
    start: i64,
}

impl RenderOnce for ElapsedActivity {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let start = self.start;
        let label = window.use_keyed_state(
            SharedString::from(format!("{}-activity-elapsed-{start}", self.surface)),
            cx,
            // Keep the label alive while mounted. Only the outer slot is watched
            // by the containing view, so ticking the label does not notify it.
            |_, cx| cx.new(|_| ElapsedLabel { start, tick_pending: false }),
        );
        label.read(cx).clone()
    }
}

struct ElapsedLabel {
    start: i64,
    tick_pending: bool,
}

impl Render for ElapsedLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.tick_pending {
            self.tick_pending = true;
            cx.spawn(async move |label, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
                let _ = label.update(cx, |label, cx| {
                    label.tick_pending = false;
                    cx.notify();
                });
            }).detach();
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_millis() as i64)
            .unwrap_or_default();
        div()
            .whitespace_nowrap()
            .text_size(px(12.0))
            .line_height(px(16.0))
            .font_family("Consolas")
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(tw::emerald_400())
            .child(SharedString::from(elapsed_label(now, self.start)))
    }
}

/// Track position: a bar and `m:ss / m:ss`, advanced locally like the game timer.
#[derive(IntoElement)]
struct TrackProgress {
    surface: &'static str,
    start: i64,
    end: i64,
}

impl RenderOnce for TrackProgress {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let (start, end) = (self.start, self.end);
        let label = window.use_keyed_state(
            SharedString::from(format!("{}-track-progress-{start}-{end}", self.surface)),
            cx,
            |_, cx| cx.new(|_| TrackLabel { start, end, tick_pending: false }),
        );
        label.read(cx).clone()
    }
}

struct TrackLabel {
    start: i64,
    end: i64,
    tick_pending: bool,
}

impl Render for TrackLabel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.tick_pending {
            self.tick_pending = true;
            cx.spawn(async move |label, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
                let _ = label.update(cx, |label, cx| {
                    label.tick_pending = false;
                    cx.notify();
                });
            })
            .detach();
        }
        let now = games::now_ms();
        let total = (self.end - self.start).max(1);
        let elapsed = (now - self.start).clamp(0, total);
        let clock = |ms: i64| format!("{}:{:02}", ms / 60000, ms / 1000 % 60);
        div()
            .mt(px(6.0))
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .h(px(3.0))
                    .w_full()
                    .rounded_full()
                    .bg(alpha(tw::white(), 0.1))
                    .overflow_hidden()
                    .child(div().h_full().w(gpui::relative(elapsed as f32 / total as f32)).rounded_full().bg(gpui::rgb(0x1db954))),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(10.0))
                    .line_height(px(10.0))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(clock(elapsed)))
                    .child(SharedString::from(clock(total))),
            )
    }
}

/// The one-line status (React `ActivityLine`): the track as "<title> dinliyor", or "<game> oynuyor", after its icon.
pub(crate) fn activity_line(activity: &Activity, max_width: Option<f32>) -> AnyElement {
    let (sentence, subject, glyph, color, subject_color, weight): (String, String, &str, gpui::Hsla, gpui::Rgba, FontWeight) = match &activity.listening {
        Some(track) => (
            crate::i18n::format("member.listening", &[("name", &track.title)]),
            track.title.clone(),
            "icons/solar-music-note-bold.svg",
            gpui::rgb(0x1db954).into(),
            Theme::text_secondary(),
            FontWeight::MEDIUM,
        ),
        None => (
            crate::i18n::format("member.playing", &[("name", &activity.name)]),
            activity.name.clone(),
            "icons/solar-gamepad-bold.svg",
            tw::green_500().into(),
            Theme::text_secondary(),
            FontWeight::MEDIUM,
        ),
    };
    let highlights = sentence.find(&subject).map(|start| {
        (
            start..start + subject.len(),
            gpui::HighlightStyle { color: Some(subject_color.into()), font_weight: Some(weight), ..Default::default() },
        )
    });
    div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .min_w_0()
        .when_some(max_width, |d, width| d.max_w(px(width)))
        .child(icon(glyph, 16.0, color).flex_none())
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(11.0))
                .text_color(Theme::text_tertiary())
                .child(gpui::StyledText::new(sentence).with_highlights(highlights)),
        )
        .into_any_element()
}

impl HomeView {
    /// "Listening to Spotify": the album art whole (it is square), the Spotify mark and a link to the track.
    fn listening_card(&mut self, surface: &'static str, activity: &Activity, track: &Listening, cx: &mut Context<Self>) -> AnyElement {
        let cover = activity.image.as_deref().and_then(|url| self.images.get_cover(url, 88, 88, cx));
        // flush against the card edge like the playing card: only the card's own corners are round
        let art = match cover {
            Some(picture) => img(picture).size_full().object_fit(ObjectFit::Cover).rounded_tl(px(7.0)).rounded_bl(px(7.0)).into_any_element(),
            None => div()
                .size_full()
                .rounded_tl(px(7.0))
                .rounded_bl(px(7.0))
                .flex()
                .items_center()
                .justify_center()
                .bg(alpha(tw::emerald_950(), 0.3))
                .child(icon("icons/solar-music-note-2-bold-duotone.svg", 24.0, alpha(tw::emerald_600(), 0.4)))
                .into_any_element(),
        };
        let title = div()
            .w_full()
            .min_w_0()
            .truncate()
            .text_size(px(13.0))
            .line_height(px(16.25))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_primary())
            .child(SharedString::from(track.title.clone()));
        let title = match track.url.clone() {
            Some(url) => title
                .id(SharedString::from(format!("{surface}-track-link")))
                .cursor_pointer()
                .hover(|style| style.underline())
                .on_click(move |_, _, cx| cx.open_url(&url))
                .into_any_element(),
            None => title.into_any_element(),
        };
        div()
            .w_full()
            .min_w_0()
            .flex_none()
            .flex()
            .items_center()
            .overflow_hidden()
            .rounded(px(8.0))
            .border_1()
            .border_color(alpha(tw::white(), 0.04))
            .bg(alpha(Theme::surface_overlay(), if Theme::kind() == ThemeKind::Light { 0.6 } else { 0.4 }))
            .child(div().size(px(88.0)).flex_none().child(art))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .mb(px(2.0))
                            .text_size(px(11.0))
                            .line_height(px(13.75))
                            .text_color(Theme::text_tertiary())
                            .child(icon("icons/provider-spotify.svg", 14.0, Theme::text_tertiary()).flex_none())
                            .child(div().min_w_0().truncate().child(SharedString::from(crate::i18n::tr("member.listeningLabel")))),
                    )
                    .child(title)
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(11.0))
                            .line_height(px(13.75))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(track.artists.clone())),
                    )
                    .children(activity.start.zip(track.end).map(|(start, end)| TrackProgress { surface, start, end })),
            )
            .into_any_element()
    }

    pub(crate) fn activity_of(&self, user_id: i64) -> Option<Activity> {
        Activity::from_presence(self.stores.presence.get(&user_id.to_string())?)
    }

    pub(crate) fn activity_card(&mut self, surface: &'static str, activity: &Activity, cx: &mut Context<Self>) -> AnyElement {
        if let Some(track) = &activity.listening {
            return self.listening_card(surface, activity, track, cx);
        }
        // The picture is cut to the slot's own shape: only then do its rounded corners show (`ObjectFit::Cover`
        // rounds the enlarged picture, whose corners are clipped away). The heights are those of the text column.
        let height = if activity.start.is_some() { 68 } else { 48 };
        let cover = activity.image.as_deref().and_then(|url| self.images.get_cover(url, 64, height, cx));

        // A percentage-height normal-flow image cannot resolve against an auto-height row.
        // Stretch the cover slot with the text and pin the image to its four edges instead.
        let cover_content = match cover {
            Some(picture) => img(picture)
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Cover)
                // React clips the picture with the card: only the card's own corners are round (inside the border)
                .rounded_tl(px(7.0))
                .rounded_bl(px(7.0))
                .into_any_element(),
            None => div()
                .absolute()
                .inset_0()
                .size_full()
                .rounded_tl(px(7.0))
                .rounded_bl(px(7.0))
                .flex()
                .items_center()
                .justify_center()
                .bg(alpha(tw::emerald_950(), 0.3))
                .child(icon(
                    "icons/solar-gamepad-bold.svg",
                    24.0,
                    alpha(tw::emerald_600(), 0.4),
                ))
                .into_any_element(),
        };

        div()
            .w_full()
            .min_w_0()
            .flex_none()
            .flex()
            .map(|mut row| { row.style().align_items = Some(gpui::AlignItems::Stretch); row })
            .overflow_hidden()
            .rounded(px(8.0))
            .border_1()
            .border_color(alpha(tw::white(), 0.04))
            .bg(alpha(
                Theme::surface_overlay(),
                if Theme::kind() == ThemeKind::Light { 0.6 } else { 0.4 },
            ))
            .child(
                div()
                    .relative()
                    .w(px(64.0))
                    .flex_none()
                    .overflow_hidden()
                    .child(cover_content),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .px(px(10.0))
                    .py(px(8.0))
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.0))
                            .line_height(px(16.25))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(activity.name.clone())),
                    )
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(11.0))
                            .line_height(px(13.75))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(crate::i18n::tr("member.playingLabel"))),
                    )
                    .children(activity.start.map(|start| {
                        div()
                            .mt(px(2.0))
                            .h(px(16.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(icon("icons/solar-gamepad-bold.svg", 12.0, tw::emerald_500()))
                            .child(ElapsedActivity { surface, start })
                    })),
            )
            .into_any_element()
    }
}
