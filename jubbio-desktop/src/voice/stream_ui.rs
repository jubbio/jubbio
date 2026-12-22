//! Stream extras of the voice room: who watches a stream (React `StreamViewersBadge`), the live quality badge
//! (`LiveStreamQualityBadge`) and the stream statistics dialog (`StreamStatsDialog`).
use super::engine;
use crate::home::HomeView;
use crate::i18n::{tr};
use crate::theme::{alpha, tw, Theme};
use crate::ui::{dialog::dialog_title, icon, Dialog};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};

impl HomeView {
    /// The name and picture of a room member by LiveKit identity (the user id).
    fn voice_person(&mut self, identity: &str) -> (String, Option<String>) {
        if self.me_id().as_deref() == Some(identity) {
            if let Some(data) = self.data() {
                return (data.me.display_name.clone().unwrap_or_else(|| data.me.username.clone()), data.me.avatar_url.clone());
            }
        }
        let (Some(guild), Some(channel)) = (self.voice.guild_id.clone(), self.voice.channel_id.clone()) else {
            return (identity.to_owned(), None);
        };
        let people = if guild.starts_with("dm-call-") { self.dm_call_people(&channel) } else { self.voice_participants(&guild, &channel) };
        people
            .into_iter()
            .find(|person| person.user_id == identity)
            .map(|person| (person.name, person.avatar_url))
            .unwrap_or_else(|| (identity.to_owned(), None))
    }

    /// `StreamViewersBadge`: an eye, up to four overlapping avatars and the count; a click opens the full list.
    /// `slot` tells the three places apart that can show the same publisher at once.
    pub(crate) fn voice_viewers_badge(&mut self, publisher: &str, slot: &'static str, height: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let viewers = self.voice.snapshot.viewers.get(publisher).cloned().unwrap_or_default();
        if viewers.is_empty() {
            return None;
        }
        let key = format!("voice-viewers-{slot}-{publisher}");
        let mut stack = div().flex().items_center();
        for (index, identity) in viewers.iter().take(4).enumerate() {
            let (name, avatar) = self.voice_person(identity);
            let face = match avatar.as_deref().filter(|url| !url.is_empty()) {
                Some(url) => self.avatar_shaped(Some(url), &name, 20.0, 9.0, Some(10.0), cx),
                None => div()
                    .size(px(20.0))
                    .rounded_full()
                    .bg(Theme::accent_primary())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(9.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(tw::black())
                    .child(SharedString::from(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()))
                    .into_any_element(),
            };
            stack = stack.child(
                div()
                    .when(index > 0, |d| d.ml(px(-8.0)))
                    .size(px(24.0))
                    .rounded_full()
                    .border_2()
                    .border_color(alpha(tw::black(), 0.6))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(face),
            );
        }
        let open_key = key.clone();
        let publisher = publisher.to_owned();
        Some(
            div()
                .id(SharedString::from(key.clone()))
                .relative()
                .h(px(height))
                .flex()
                .items_center()
                .gap(px(8.0))
                .pl(px(8.0))
                .pr(px(12.0))
                .rounded_full()
                .bg(alpha(tw::black(), 0.55))
                .border_1()
                .border_color(alpha(tw::white(), 0.1))
                .cursor_pointer()
                .hover(|style| style.bg(alpha(tw::black(), 0.7)))
                .child(crate::ui::anchor::probe(key))
                .child(icon("icons/solar-eye-bold-duotone.svg", 16.0, alpha(tw::white(), 0.8)))
                .child(stack)
                .child(
                    div()
                        .text_size(px(12.0))
                        .font(crate::theme::tabular(crate::theme::inter(FontWeight::SEMIBOLD)))
                        .text_color(tw::white())
                        .child(SharedString::from(viewers.len().to_string())),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let same = this.voice.viewers_open.as_ref().is_some_and(|(open, key)| *open == publisher && *key == open_key);
                    this.voice.viewers_open = if same { None } else { Some((publisher.clone(), open_key.clone())) };
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    /// The list that opens under a viewers badge (`PopoverContent align="end" w-60`).
    pub(crate) fn voice_viewers_popover(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use gpui::{point, Corner};
        let (publisher, key) = self.voice.viewers_open.clone()?;
        let badge = crate::ui::anchor::bounds(&key)?;
        let viewers = self.voice.snapshot.viewers.get(&publisher).cloned().unwrap_or_default();
        if viewers.is_empty() {
            self.voice.viewers_open = None;
            return None;
        }
        let me = self.me_id();
        let mut list = div().id("voice-viewers-list").flex().flex_col().max_h(px(240.0)).overflow_y_scroll();
        for identity in &viewers {
            let (name, avatar) = self.voice_person(identity);
            let is_me = me.as_deref() == Some(identity.as_str());
            let face = match avatar.as_deref().filter(|url| !url.is_empty()) {
                Some(url) => self.avatar_shaped(Some(url), &name, 28.0, 12.0, Some(14.0), cx),
                None => div()
                    .size(px(28.0))
                    .rounded_full()
                    .bg(Theme::accent_primary())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(tw::black())
                    .child(SharedString::from(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()))
                    .into_any_element(),
            };
            let label = if is_me { format!("{name} ({})", tr("dm.you")) } else { name };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(8.0))
                    .hover(|style| style.bg(alpha(tw::white(), 0.1)))
                    .child(face)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(tw::white())
                            .child(SharedString::from(label)),
                    )
                    .child(icon("icons/solar-eye-bold.svg", 14.0, tw::green_400())),
            );
        }
        let weak = cx.entity().downgrade();
        let dismiss_key = key.clone();
        Some(
            crate::ui::popover(point(badge.right(), badge.bottom() + px(8.0)))
                .anchor(Corner::TopRight)
                .width(px(240.0))
                .bare()
                .priority(200)
                .on_dismiss(move |window, cx| {
                    // the badge toggles the list itself
                    if crate::ui::anchor::bounds(&dismiss_key).is_some_and(|bounds| bounds.contains(&window.mouse_position())) {
                        return;
                    }
                    let _ = weak.update(cx, |this, cx| {
                        this.voice.viewers_open = None;
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .w_full()
                        .p(px(8.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(alpha(tw::white(), 0.1))
                        .bg(alpha(tw::black(), 0.8))
                        .shadow_xl()
                        .child(
                            div()
                                .px(px(8.0))
                                .py(px(4.0))
                                .text_size(px(11.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(alpha(tw::white(), 0.5))
                                .child(SharedString::from(format!("{} · {}", tr("voice.streamViewers").to_uppercase(), viewers.len()))),
                        )
                        .child(list),
                )
                .into_any_element(),
        )
    }

    /// `LiveStreamQualityBadge`: the height and frame rate the screen share really goes out with.
    pub(crate) fn voice_live_quality_badge(&self) -> Option<AnyElement> {
        if !self.voice.snapshot.screen {
            return None;
        }
        let live = self.voice.snapshot.screen_live.filter(|(height, _)| *height > 0);
        let text = |value: String| {
            div().text_size(px(12.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::SEMIBOLD))).text_color(tw::white()).child(SharedString::from(value))
        };
        Some(
            div()
                .h(px(40.0))
                .px(px(14.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded_full()
                .bg(alpha(tw::black(), 0.45))
                .border_1()
                .border_color(alpha(tw::white(), 0.1))
                .child(icon("icons/solar-screencast-bold-duotone.svg", 16.0, tw::green_400()))
                .child(text(live.map(|(height, _)| format!("{height}p")).unwrap_or_else(|| "—".into())))
                .child(div().size(px(4.0)).rounded_full().bg(alpha(tw::white(), 0.3)))
                .child(text(live.map(|(_, fps)| format!("{fps} FPS")).unwrap_or_else(|| "—".into())))
                .into_any_element(),
        )
    }

    // --- the statistics dialog ---------------------------------------------------------------------------------------

    /// Whether the tile of `user` has a received picture (`hasVideo && isSubscribed && !isLocal`).
    pub(crate) fn voice_tile_has_remote_video(&self, user: &str, screen: bool) -> bool {
        self.me_id().as_deref() != Some(user) && self.voice.snapshot.videos.values().any(|video| video.identity == user && video.screen == screen)
    }

    /// The statistics of the stream a user sends: the received video whose track matches the picture we decode.
    fn voice_stream_stat(&self, user: &str, screen: bool) -> Option<engine::VideoStat> {
        let sid = self.voice.snapshot.videos.iter().find(|(_, video)| video.identity == user && video.screen == screen).map(|(sid, _)| sid.clone())?;
        self.voice.snapshot.stats.as_ref()?.videos.iter().find(|stat| stat.inbound && stat.track == sid).cloned()
    }

    /// `StreamStatsDialog`: quality, resolution, fps, bitrate, jitter, packet loss and dropped frames of one stream.
    pub(crate) fn voice_stream_stats_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (user, screen, name) = self.voice.stream_stats.clone()?;
        let stat = self.voice_stream_stat(&user, screen);
        let weak = cx.entity().downgrade();
        let row = |glyph: &'static str, label: String, value: String, color: gpui::Rgba, last: bool| {
            div()
                .flex()
                .items_center()
                .justify_between()
                .py(px(8.0))
                .when(!last, |d| d.border_b_1().border_color(alpha(Theme::border_subtle(), 0.5)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(icon(glyph, 14.0, Theme::text_tertiary()))
                        .child(div().text_size(px(14.0)).text_color(Theme::text_secondary()).child(SharedString::from(label))),
                )
                .child(div().font_family("Consolas").text_size(px(14.0)).text_color(color).child(SharedString::from(value)))
        };
        let body = match &stat {
            None => div()
                .py(px(24.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.0))
                .child(icon("icons/solar-danger-triangle-bold-duotone.svg", 32.0, Theme::text_muted()))
                .child(div().text_size(px(14.0)).text_color(Theme::text_tertiary()).child(tr("voice.stats.unavailable"))),
            Some(stat) => {
                // `getQualityIndicator`
                let bitrate = stat.kbps.round() as i64;
                let (label, color) = if stat.packets_lost > 50 || stat.frames_dropped > 10 || stat.jitter_ms > 50.0 {
                    (crate::i18n::tr("voice.stats.poor"), tw::red_400())
                } else if stat.packets_lost > 10 || stat.frames_dropped > 5 || stat.jitter_ms > 30.0 || bitrate < 500 {
                    (crate::i18n::tr("voice.stats.fair"), tw::yellow_400())
                } else {
                    (crate::i18n::tr("voice.stats.good"), tw::green_400())
                };
                let primary = Theme::text_primary();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(12.0))
                            .bg(alpha(Theme::surface_inset(), 0.5))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(icon("icons/solar-pulse-bold-duotone.svg", 16.0, color))
                                    .child(div().text_size(px(14.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary()).child(crate::i18n::tr("voice.screenShare.quality"))),
                            )
                            .child(div().text_size(px(14.0)).font(crate::theme::inter(FontWeight::BOLD)).text_color(color).child(label)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(row("icons/solar-monitor-bold-duotone.svg", tr("voice.stats.resolution").to_string(), stat.resolution.replace('×', "x"), primary, false))
                            .child(row("icons/solar-bolt-bold-duotone.svg", "FPS".into(), stat.fps.to_string(), primary, false))
                            .child(row("icons/solar-wi-fi-router-bold-duotone.svg", "Bitrate".into(), format!("{bitrate} kbps"), primary, false))
                            .child(row("icons/solar-pulse-bold-duotone.svg", "Jitter".into(), format!("{:.1} ms", stat.jitter_ms), if stat.jitter_ms > 30.0 { tw::yellow_400() } else { primary }, false))
                            .child(row("icons/solar-graph-down-bold-duotone.svg", tr("voice.stats.packetLoss").to_string(), stat.packets_lost.to_string(), if stat.packets_lost > 10 { tw::red_400() } else { primary }, false))
                            .child(row("icons/solar-danger-triangle-bold-duotone.svg", tr("voice.stats.framesDropped").to_string(), stat.frames_dropped.to_string(), if stat.frames_dropped > 5 { tw::red_400() } else { primary }, true)),
                    )
            }
        };
        let _ = name;
        Some(
            Dialog::new("voice-stream-stats")
                .plain()
                .max_width(384.0)
                .priority(215)
                .on_dismiss(move |_, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.voice.stream_stats = None;
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(16.0))
                        .py(px(12.0))
                        .border_b_1()
                        .border_color(Theme::border_subtle())
                        .child(icon("icons/solar-pulse-bold-duotone.svg", 16.0, Theme::accent_primary()))
                        .child(dialog_title(crate::i18n::tr("voice.stats.streamStats"), 16.0)),
                )
                .child(div().px(px(16.0)).py(px(12.0)).child(body))
                .into_any_element(),
        )
    }
}
