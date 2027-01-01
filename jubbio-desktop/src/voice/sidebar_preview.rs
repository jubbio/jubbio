//! The hover card of a streaming participant in the channel sidebar (React `StreamPreviewHover` + `StreamPreviewImage`
//! + `watchStreamFromSidebar`): the latest thumbnail of the stream (refreshed every five seconds while the pointer is
//! over the row or the card), and a key that joins the room, waits for the stream and watches it.
use crate::home::HomeView;
use crate::i18n::{tr};
use crate::theme::{alpha, tw, Theme};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use std::sync::Arc;
use std::time::Duration;

/// What the thumbnail area says while there is no picture.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PreviewNote {
    Loading,
    Started,
    Forbidden,
}

#[derive(Clone)]
pub struct SidebarPreview {
    pub image: Option<Arc<gpui::RenderImage>>,
    pub note: PreviewNote,
}

fn key(guild: &str, channel: &str, user: &str) -> String {
    format!("{guild}:{channel}:{user}")
}

impl HomeView {
    pub(crate) fn clear_stream_previews(&mut self, guild: Option<&str>, channel: Option<&str>) {
        let prefix = match (guild, channel) {
            (Some(g), Some(c)) => format!("{g}:{c}:"),
            (Some(g), None) => format!("{g}:"),
            _ => String::new(),
        };
        self.voice.sidebar_previews.retain(|id, _| !id.starts_with(&prefix));
        if self.voice.sidebar_preview_active.as_ref().is_some_and(|id| id.starts_with(&prefix)) {
            self.voice.sidebar_preview_active = None;
            self.voice.sidebar_preview_task = None;
        }
        if self.voice.sidebar_watching.as_ref().is_some_and(|id| id.starts_with(&prefix)) {
            self.voice.sidebar_watching = None;
            self.voice.sidebar_watch_task = None;
        }
    }

    /// The pointer entered or left a streaming participant's row: start or stop refreshing its thumbnail.
    pub(crate) fn sidebar_preview_hover(&mut self, guild: &str, channel: &str, user: &str, hovered: bool, cx: &mut Context<Self>) {
        let id = key(guild, channel, user);
        if !hovered || !self.stream_preview_allowed(guild, channel) {
            // the card keeps the refresh going while the pointer is on it; the loop ends when nobody is over either
            return;
        }
        if self.voice.sidebar_preview_active.as_deref() == Some(id.as_str()) {
            return;
        }
        self.voice.sidebar_preview_active = Some(id.clone());
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let (guild, channel, user) = (guild.to_owned(), channel.to_owned(), user.to_owned());
        self.voice.sidebar_preview_task = Some(cx.spawn(async move |this, cx| {
            let Ok(user_id) = user.parse::<i64>() else { return };
            let mut idle_rounds = 0;
            loop {
                if !this.update(cx, |this, _| {
                    this.voice.sidebar_preview_active.as_deref() == Some(id.as_str())
                        && this.stream_preview_allowed(&guild, &channel)
                }).unwrap_or(false) {
                    break;
                }
                let (request_session, g, c) = (session.clone(), guild.clone(), channel.clone());
                let result = cx
                    .background_spawn(async move {
                        let api = crate::app_api::AppApi::for_session(request_session, 0).map_err(|_| None)?;
                        crate::rest::stream_preview::get(&api, &g, &c, user_id).map_err(|error| error.status)
                    })
                    .await;
                let preview = match result {
                    Ok(bytes) => {
                        let image = image::load_from_memory(&bytes)
                            .ok()
                            .map(|image| Arc::new(gpui::RenderImage::new([image::Frame::new(image.to_rgba8())])));
                        SidebarPreview { note: PreviewNote::Started, image }
                    }
                    Err(Some(401 | 403)) => SidebarPreview { image: None, note: PreviewNote::Forbidden },
                    Err(_) => SidebarPreview { image: None, note: PreviewNote::Started },
                };
                let forbidden = preview.note == PreviewNote::Forbidden;
                let id = key(&guild, &channel, &user);
                let alive = this
                    .update(cx, |this, cx| {
                        if this.voice.sidebar_preview_active.as_deref() != Some(id.as_str())
                            || !this.stream_preview_allowed(&guild, &channel) {
                            return false;
                        }
                        this.voice.sidebar_previews.insert(id.clone(), preview);
                        cx.notify();
                        this.voice.sidebar_preview_active.as_deref() == Some(id.as_str())
                    })
                    .unwrap_or(false);
                if !alive || forbidden {
                    break;
                }
                cx.background_executor().timer(Duration::from_secs(5)).await;
                // stop after a minute without the card: nobody is looking any more
                idle_rounds += 1;
                if idle_rounds > 12 {
                    break;
                }
            }
            let _ = this.update(cx, |this, _| {
                if this.voice.sidebar_preview_active.as_deref() == Some(key(&guild, &channel, &user).as_str()) {
                    this.voice.sidebar_preview_active = None;
                }
            });
        }));
        cx.notify();
    }

    /// The card's content: the thumbnail (or the note and the watch key), the name and "sharing".
    pub(crate) fn sidebar_preview_card(&mut self, guild: &str, channel: &str, user: &str, name: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.stream_preview_allowed(guild, channel) {
            return Vec::new();
        }
        let id = key(guild, channel, user);
        let preview = self.voice.sidebar_previews.get(&id).cloned().unwrap_or(SidebarPreview { image: None, note: PreviewNote::Loading });
        let watching = self.voice.sidebar_watching.as_deref() == Some(id.as_str());
        let error = self.voice.sidebar_watch_error.clone().filter(|_| self.voice.sidebar_watch_error_for.as_deref() == Some(id.as_str()));
        let (g, c, u) = (guild.to_owned(), channel.to_owned(), user.to_owned());
        let watch_button = div()
            .id(SharedString::from(format!("sidebar-watch-{id}")))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(6.0))
            .bg(Theme::accent_primary())
            .text_size(px(12.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(tw::black())
            .shadow_lg()
            .when(watching, |button| button.opacity(0.6))
            .when(!watching, |button| button.cursor_pointer().hover(|style| style.opacity(0.9)))
            .child(tr("voice.screenShare.watchStream"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.sidebar_watch_stream(g.clone(), c.clone(), u.clone(), cx);
            }));
        let note = match preview.note {
            PreviewNote::Loading => tr("voice.screenShare.previewLoading"),
            PreviewNote::Started => tr("voice.screenShare.streamStarted"),
            PreviewNote::Forbidden => tr("voice.screenShare.previewForbidden"),
        };
        let picture = match preview.image {
            // the picture with a red live tag, and the watch key over a dark veil while the pointer is on it
            Some(image) => div()
                .id(SharedString::from(format!("sidebar-preview-{id}")))
                .group(SharedString::from(format!("sidebar-preview-group-{id}")))
                .relative()
                .w_full()
                .h(px(148.0))
                .rounded(px(6.0))
                .overflow_hidden()
                .bg(tw::black())
                .child(crate::media::picture(image, format!("sidebar-preview-image-{id}")).size_full().object_fit(gpui::ObjectFit::Contain))
                .child(
                    div()
                        .absolute()
                        .top(px(8.0))
                        .right(px(8.0))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(4.0))
                        .bg(tw::red_500())
                        .text_size(px(9.0))
                        .font(crate::theme::inter(FontWeight::BOLD))
                        .text_color(tw::white())
                        .child(tr("voice.screenShare.live")),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(alpha(tw::black(), 0.45))
                        .opacity(0.0)
                        .group_hover(SharedString::from(format!("sidebar-preview-group-{id}")), |style| style.opacity(1.0))
                        .child(watch_button),
                )
                .into_any_element(),
            None => div()
                .w_full()
                .h(px(148.0))
                .rounded(px(6.0))
                .bg(tw::black())
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .px(px(16.0))
                .child(crate::ui::icon("icons/solar-screencast-bold-duotone.svg", 28.0, Theme::text_tertiary()))
                .child(div().text_size(px(12.0)).text_color(Theme::text_secondary()).text_center().child(note))
                .child(watch_button)
                .into_any_element(),
        };
        let mut content = vec![
            picture.into_any_element(),
            div()
                .px(px(4.0))
                .pb(px(4.0))
                .pt(px(8.0))
                .child(div().truncate().text_size(px(14.0)).font(crate::theme::inter(FontWeight::MEDIUM)).child(SharedString::from(name.to_owned())))
                .child(div().mt(px(2.0)).text_size(px(10.0)).text_color(Theme::text_tertiary()).child(tr("voice.screenShare.sharing")))
                .into_any_element(),
        ];
        if let Some(error) = error {
            content.push(div().px(px(4.0)).pb(px(4.0)).text_size(px(12.0)).text_color(tw::red_400()).child(SharedString::from(error)).into_any_element());
        }
        content
    }

    /// `watchStreamFromSidebar`: checks the access, joins the room when needed, waits until the stream is there, watches
    /// it and opens the channel page.
    fn sidebar_watch_stream(&mut self, guild: String, channel: String, user: String, cx: &mut Context<Self>) {
        let id = key(&guild, &channel, &user);
        if self.voice.sidebar_watching.is_some() || !self.stream_preview_allowed(&guild, &channel) {
            return;
        }
        let Ok(user_id) = user.parse::<i64>() else { return };
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        self.voice.sidebar_watching = Some(id.clone());
        self.voice.sidebar_watch_error = None;
        cx.notify();
        let channel_name = self
            .server
            .as_ref()
            .and_then(|server| match &server.channels {
                crate::home::Fetch::Ready(categories) => categories.iter().flat_map(|category| category.channels.iter()).find(|row| row.id == channel).map(|row| row.name.clone()),
                _ => None,
            })
            .unwrap_or_else(|| tr("voice.screenShare.voiceChannel").to_owned());
        self.voice.sidebar_watch_task = Some(cx.spawn(async move |this, cx| {
            // the access is checked on the server before anything happens (cached thumbnails never authorise a watch)
            let (check_session, g, c) = (session.clone(), guild.clone(), channel.clone());
            let access = cx
                .background_spawn(async move {
                    let api = crate::app_api::AppApi::for_session(check_session, 0).map_err(|_| None)?;
                    crate::rest::stream_preview::check_access(&api, &g, &c, user_id).map_err(|error| error.status)
                })
                .await;
            let finish = |this: &mut HomeView, message: Option<String>, cx: &mut Context<HomeView>| {
                this.voice.sidebar_watching = None;
                this.voice.sidebar_watch_error_for = message.as_ref().map(|_| id.clone());
                this.voice.sidebar_watch_error = message;
                cx.notify();
            };
            if let Err(status) = access {
                let message = if matches!(status, Some(401 | 403)) { tr("voice.screenShare.joinForbidden") } else { tr("voice.screenShare.watchFailed") };
                let _ = this.update(cx, |this, cx| finish(this, Some(message.to_string()), cx));
                return;
            }
            let joined = this
                .update(cx, |this, cx| {
                    if !this.stream_preview_allowed(&guild, &channel) { return false; }
                    if !(this.voice.is_in(&channel) && this.voice.status == super::VoiceStatus::Joined) {
                        this.sidebar_join_voice(guild.clone(), channel.clone(), channel_name.clone(), cx);
                    }
                    this.voice.is_in(&channel) || this.pending_voice_entry(&guild, &channel)
                })
                .unwrap_or(false);
            if !joined {
                let _ = this.update(cx, |this, cx| finish(this, Some(tr("voice.screenShare.watchFailed").to_string()), cx));
                return;
            }
            // wait (15 s at most) for the room to be up and the stream to be published
            for _ in 0..150 {
                let (waiting, ready) = this
                    .update(cx, |this, _| {
                        let in_room = this.voice.is_in(&channel);
                        (in_room || this.pending_voice_entry(&guild, &channel), in_room
                            && this.voice.status == super::VoiceStatus::Joined
                            && this.voice.snapshot.media.contains(&(user.clone(), true)))
                    })
                    .unwrap_or((false, false));
                if !waiting { break; }
                if ready {
                    let _ = this.update(cx, |this, cx| {
                        if !this.stream_preview_allowed(&guild, &channel) {
                            finish(this, Some(tr("voice.screenShare.joinForbidden").to_string()), cx);
                            return;
                        }
                        this.voice_set_watch(std::iter::once(user.clone()).collect(), cx);
                        this.open_voice_media(cx);
                        finish(this, None, cx);
                    });
                    return;
                }
                cx.background_executor().timer(Duration::from_millis(100)).await;
            }
            let _ = this.update(cx, |this, cx| finish(this, Some(tr("voice.screenShare.watchFailed").to_string()), cx));
        }));
    }
}
