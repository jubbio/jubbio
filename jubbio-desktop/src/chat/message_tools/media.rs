use super::media_policy::{self, AudioKey};
use crate::{
    app_api::{Attachment, Message},
    home::HomeView,
    i18n::tr,
    theme::Theme,
};
use crate::audio_player::BARS;
use crate::video::audio::{self, Event};
use gpui::{div, prelude::*, px, AnyElement, Bounds, Context, Pixels, Window};
use std::{cell::Cell, rc::Rc, time::Duration};

/// The waveform a played file turned out to have, and its length in seconds.
#[derive(Clone, Copy, Default)]
pub(super) struct Wave {
    bars: Option<[f32; BARS]>,
    length: f32,
}

pub(super) struct Playing {
    key: AudioKey,
    source: String,
    jump_pending: bool,
    floating: bool,
    /// Whether the waveform was painted inside the list in this frame. The list paints its cells before the
    /// overlay, which reads and clears the slot.
    inline: Rc<Cell<bool>>,
    /// Window area of the waveform, to turn a click into a position.
    area: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The sound this player drives (`video::audio`).
    sound: u64,
    /// What the button asked for; the sound follows a moment later.
    playing: bool,
    /// The position moves on from the last report only while sound comes out.
    running: bool,
    /// Finished: no floating controls, and the next press starts over.
    ended: bool,
    failed: bool,
    at: f32,
    since: std::time::Instant,
    /// Filled bars and the time on screen: nothing is drawn again until one of them changes.
    shown: (usize, String),
    _reports: gpui::Task<()>,
}

/// What the message row draws.
pub(in crate::chat) struct Look {
    pub active: bool,
    pub playing: bool,
    pub failed: bool,
    pub bars: [f32; BARS],
    pub filled: usize,
    pub remaining: String,
    pub area: Option<Rc<Cell<Option<Bounds<Pixels>>>>>,
    pub inline: Option<Rc<Cell<bool>>>,
}

/// Filled bars and the remaining time, as React's `draw`.
fn progress(at: f32, length: f32) -> (usize, String) {
    if length <= 0. {
        return (0, "0:00".into());
    }
    let part = (at / length).clamp(0., 1.);
    let filled = (0..BARS).filter(|bar| (*bar as f32 / BARS as f32) < part).count();
    let left = length - at;
    let left = if left > 0.5 { left as u32 } else { 0 };
    (filled, format!("{}:{:02}", left / 60, left % 60))
}

impl Playing {
    fn position(&self, length: f32) -> f32 {
        let at = if self.running { self.at + self.since.elapsed().as_secs_f32() } else { self.at };
        if length > 0. { at.min(length) } else { at }
    }
}

fn valid_url(url: &str) -> Option<reqwest::Url> {
    reqwest::Url::parse(url)
        .ok()
        .filter(|u| u.scheme() == "https" && u.username().is_empty() && u.password().is_none() && u.host().is_some())
}

impl HomeView {
    pub(in crate::chat) const AUDIO_STRIP_HEIGHT: f32 = 52.;

    fn accessible_media(&self, row: &Message) -> bool {
        self.open_scope().is_some_and(|(_, channel)| channel == row.channel_id)
            && media_policy::media_visible(
                row.flags,
                row.deleted_at.is_some() || super::super::expiry::message_expired(row),
                Self::message_ephemeral(row),
                self.can_read_chat_history() && !self.message_ui.read_only,
                self.stores.blocked_users.contains_key(&row.author_id),
            )
    }

    fn current_attachment(&self, message: &str, file: &str, url: &str) -> bool {
        self.open_rows().is_some_and(|rows| {
            rows.iter().any(|row| {
                row.id == message
                    && self.accessible_media(row)
                    && row.attachments.iter().any(|a| a.id == file && a.url == url)
            })
        })
    }

    /// The play button: starts `attachment`, or pauses and resumes it when it is the one in the player.
    pub(crate) fn play_message_audio(
        &mut self,
        id: &str,
        attachment: &Attachment,
        window: Option<&Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !attachment.content_type.starts_with("audio/")
            || valid_url(&attachment.url).is_none()
            || !self.current_attachment(id, &attachment.id, &attachment.url)
        {
            return false;
        }
        let Some((_, channel)) = self.open_scope() else {
            return false;
        };
        let key = AudioKey {
            generation: self.realtime.generation,
            channel,
            message: id.to_owned(),
            file: attachment.id.clone(),
        };
        if let Some(active) = self
            .message_ui
            .tools
            .playing
            .as_mut()
            .filter(|active| active.key == key && active.source == attachment.url && !active.failed)
        {
            active.playing = !active.playing;
            if active.playing {
                active.ended = false;
                audio::play(active.sound);
            } else {
                // hold the place the listener saw until the sound reports its own
                let length = self.message_ui.tools.waves.get(&active.source).map_or(0., |wave| wave.length);
                active.at = active.position(length);
                active.running = false;
                audio::pause(active.sound);
            }
            cx.notify();
            return true;
        }
        // one player for the whole chat, the thread beside it included
        self.forget_parked_audio();
        let (sound, reports) = audio::open(window, &attachment.url);
        let task = cx.spawn(async move |view, cx| {
            use futures_util::future::{select, Either};
            loop {
                let timer = cx.background_executor().timer(Duration::from_millis(50));
                let running = view.update(cx, |view, _| view.audio_by_sound(sound).is_some_and(|active| active.running));
                let report = match running {
                    Err(_) => return,
                    Ok(false) => match reports.recv().await {
                        Ok(report) => Some(report),
                        Err(_) => return,
                    },
                    Ok(true) => match select(Box::pin(reports.recv()), timer).await {
                        Either::Left((Ok(report), _)) => Some(report),
                        Either::Left((Err(_), _)) => return,
                        Either::Right(_) => None,
                    },
                };
                let keep = view.update(cx, |view, cx| view.follow_audio(sound, report, cx)).unwrap_or(false);
                if !keep {
                    return;
                }
            }
        });
        self.message_ui.tools.playing = Some(Playing {
            key,
            source: attachment.url.clone(),
            jump_pending: false,
            floating: false,
            inline: Default::default(),
            area: Default::default(),
            sound,
            playing: true,
            running: false,
            ended: false,
            failed: false,
            at: 0.,
            since: std::time::Instant::now(),
            shown: Default::default(),
            _reports: task,
        });
        cx.notify();
        true
    }

    /// The player with this sound, in the pane in use or in the one beside it.
    fn audio_by_sound(&mut self, sound: u64) -> Option<&mut Playing> {
        if self.message_ui.tools.playing.as_ref().is_some_and(|active| active.sound == sound) {
            return self.message_ui.tools.playing.as_mut();
        }
        self.parked_audio()?.as_mut().filter(|active| active.sound == sound)
    }

    fn forget_parked_audio(&mut self) {
        if let Some(slot) = self.parked_audio() {
            *slot = None;
        }
    }

    /// Applies a report, or moves the progress on. False when the player is gone.
    fn follow_audio(&mut self, sound: u64, report: Option<audio::Report>, cx: &mut Context<Self>) -> bool {
        let Some(source) = self.audio_by_sound(sound).map(|active| active.source.clone()) else {
            return false;
        };
        if let Some(report) = &report {
            if report.event == Event::Closed {
                if self.message_ui.tools.playing.as_ref().is_some_and(|active| active.sound == sound) {
                    self.message_ui.tools.playing = None;
                } else {
                    self.forget_parked_audio();
                }
                cx.notify();
                return false;
            }
            if report.length > 0. || report.bars.is_some() {
                let waves = &mut self.message_ui.tools.waves;
                if waves.len() >= 256 && !waves.contains_key(&source) {
                    waves.clear();
                }
                let wave = waves.entry(source.clone()).or_default();
                wave.bars = report.bars.or(wave.bars);
                if report.length > 0. {
                    wave.length = report.length;
                }
            }
        }
        let length = self.message_ui.tools.waves.get(&source).map_or(0., |wave| wave.length);
        let mut changed = report.as_ref().is_some_and(|report| report.bars.is_some());
        let Some(active) = self.audio_by_sound(sound) else { return false };
        if let Some(report) = report {
            let before = (active.playing, active.failed, active.ended);
            active.at = report.at;
            active.since = std::time::Instant::now();
            match report.event {
                // a pause pressed before the page was there
                Event::Ready if !active.playing => audio::pause(sound),
                Event::Playing => (active.playing, active.running, active.ended) = (true, true, false),
                Event::Waiting => active.running = false,
                Event::Paused => (active.playing, active.running) = (false, false),
                Event::Ended => {
                    (active.playing, active.running, active.ended, active.at) = (false, false, true, 0.);
                }
                Event::Failed => (active.playing, active.running, active.failed) = (false, false, true),
                Event::Ready | Event::Time | Event::Closed => {}
            }
            changed |= before != (active.playing, active.failed, active.ended);
        }
        let shown = progress(active.position(length), length);
        if active.shown != shown {
            active.shown = shown;
            changed = true;
        }
        if changed {
            cx.notify();
        }
        true
    }

    /// `part` is 0 to 1 of the length.
    pub(in crate::chat) fn seek_message_audio(&mut self, part: f32, cx: &mut Context<Self>) {
        let tools = &mut self.message_ui.tools;
        let Some(active) = tools.playing.as_mut() else { return };
        let length = tools.waves.get(&active.source).map_or(0., |wave| wave.length);
        if length <= 0. {
            return;
        }
        let part = part.clamp(0., 1.);
        active.at = part * length;
        active.since = std::time::Instant::now();
        active.shown = progress(active.at, length);
        audio::seek(active.sound, part);
        cx.notify();
    }

    pub(crate) fn stop_message_audio(&mut self) {
        if self.message_ui.tools.playing.take().is_some() {
            audio::close();
        }
    }

    pub(in crate::chat) fn take_audio_jump(&mut self) -> Option<&str> {
        let playing = self.message_ui.tools.playing.as_mut()?;
        std::mem::take(&mut playing.jump_pending).then_some(playing.key.message.as_str())
    }

    pub(in crate::chat) fn audio_look(&self, row: &Message, file: &Attachment) -> Look {
        let tools = &self.message_ui.tools;
        let wave = tools.waves.get(&file.url).copied().unwrap_or_default();
        let active = tools.playing.as_ref().filter(|playing| {
            !self.message_ui.read_only
                && playing.key.current(self.realtime.generation, &row.channel_id)
                && playing.key.message == row.id
                && playing.key.file == file.id
                && playing.source == file.url
        });
        let (filled, remaining) = progress(active.map_or(0., |playing| playing.position(wave.length)), wave.length);
        Look {
            active: active.is_some(),
            playing: active.is_some_and(|playing| playing.playing),
            failed: active.is_some_and(|playing| playing.failed),
            bars: wave.bars.unwrap_or_else(|| crate::audio_player::placeholder_bars(&file.url)),
            filled,
            remaining,
            area: active.map(|playing| playing.area.clone()),
            inline: active.map(|playing| playing.inline.clone()),
        }
    }

    pub(in crate::chat) fn audio_floating(&self) -> bool {
        self.message_ui
            .tools
            .playing
            .as_ref()
            .is_some_and(|playing| playing.floating && !playing.ended && !playing.failed)
    }

    /// React `AudioPlaybackBar.tsx`: the way back to the message, and stop, while its player is scrolled away.
    pub(crate) fn audio_strip(&mut self, ready: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::ui::tooltip::SimpleTooltip;
        let playing = self.message_ui.tools.playing.as_ref()?;
        if !self
            .open_scope()
            .is_some_and(|(_, c)| playing.key.current(self.realtime.generation, &c))
            || !self.can_read_chat_history()
            || self.gallery.is_some()
            || (ready && !self.current_attachment(&playing.key.message, &playing.key.file, &playing.source))
        {
            self.stop_message_audio();
            return None;
        }
        audio::keep();
        if !ready {
            return None;
        }

        let id = playing.key.message.clone();
        let inline = playing.inline.clone();
        let floating = playing.floating;
        let weak = cx.weak_entity();
        let observer = gpui::canvas(
            |_, _, _| (),
            move |_, _, _, cx| {
                let next = !inline.take();
                if next != floating {
                    let weak = weak.clone();
                    let inline = inline.clone();
                    cx.defer(move |cx| {
                        let _ = weak.update(cx, |view, cx| {
                            let current = view.message_ui.tools.playing.as_mut();
                            if let Some(active) = current.filter(|active| Rc::ptr_eq(&active.inline, &inline)) {
                                active.floating = next;
                                cx.notify();
                                return;
                            }
                            let parked = view.parked_audio().and_then(|slot| slot.as_mut());
                            if let Some(active) = parked.filter(|active| Rc::ptr_eq(&active.inline, &inline)) {
                                active.floating = next;
                                cx.notify();
                            }
                        });
                    });
                }
            },
        )
        .absolute()
        .size_0();
        let row = div().absolute().top(px(10.)).left_0().right_0().flex().justify_center().px(px(12.)).child(observer);
        if !self.audio_floating() {
            return Some(row.into_any_element());
        }
        let back = {
            let target = id.clone();
            div()
                .id("conversation.audioJump")
                .debug_selector(|| "conversation.audioJump".to_owned())
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded_full()
                .px(px(12.))
                .py(px(6.))
                .cursor_pointer()
                .hover(|s| s.bg(Theme::interactive_hover()).text_color(Theme::text_primary()))
                .child(crate::ui::icon("icons/solar-soundwave-bold-duotone.svg", 16., Theme::accent_primary_text()).flex_none())
                .child(div().min_w_0().truncate().child(tr("conversation.audioJump")))
                .child(crate::ui::icon("icons/lucide-arrow-up-right.svg", 14., Theme::text_secondary()).flex_none())
                .on_click(cx.listener(move |view, _, _, cx| {
                    let Some((guild, channel)) = view.open_scope() else { return };
                    if !view.audio_message_current(&channel, &target) {
                        return;
                    }
                    if let Some(playing) = view.message_ui.tools.playing.as_mut() {
                        playing.jump_pending = true;
                    }
                    view.open_message_destination(guild, channel, Some(target.clone()), cx);
                }))
        };
        let stop = div()
            .id("conversation.stop")
            .debug_selector(|| "conversation.stop".to_owned())
            .size(px(32.))
            .rounded_full()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(Theme::interactive_hover()))
            .child(crate::ui::icon(crate::ui::action_icons::STOP, 16., Theme::text_secondary()))
            .simple_tooltip("conversation.stop", tr("conversation.stop"))
            .on_click(cx.listener(move |view, _, _, cx| {
                let Some((_, channel)) = view.open_scope() else { return };
                if view.audio_message_current(&channel, &id) {
                    view.stop_message_audio();
                    cx.notify();
                }
            }));
        let bar = div()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(4.))
            .p(px(4.))
            .rounded_full()
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_raised())
            .shadow_lg()
            .block_mouse_except_scroll()
            .text_size(px(14.))
            .line_height(px(20.))
            .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
            .text_color(Theme::text_secondary())
            .child(back)
            .child(div().w(px(1.)).h(px(16.)).flex_none().bg(Theme::border_default()))
            .child(stop);
        Some(row.child(bar).into_any_element())
    }

    fn audio_message_current(&self, channel: &str, message: &str) -> bool {
        self.message_ui.tools.playing.as_ref().is_some_and(|p| {
            p.key.current(self.realtime.generation, channel)
                && p.key.message == message
                && self.current_attachment(message, &p.key.file, &p.source)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_fills_bars_and_counts_down_like_the_web() {
        assert_eq!(progress(3., 0.), (0, "0:00".into()));
        assert_eq!(progress(0., 65.9), (0, "1:05".into()));
        assert_eq!(progress(5., 10.), (16, "0:05".into()));
        assert_eq!(progress(9.7, 10.), (BARS, "0:00".into()));
    }
}
