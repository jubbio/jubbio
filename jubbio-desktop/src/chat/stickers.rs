use crate::{
    app_api::{stickers::Sticker, Message},
    home::HomeView,
    i18n::tr,
    theme::Theme,
    ui::{icon, tooltip::SimpleTooltip},
};
use gpui::{div, prelude::*, px, AnyElement, Context, SharedString};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, OnceLock,
};

pub(crate) mod links;
mod panel;
mod preferences;
pub(crate) use preferences::Preferences;
pub(crate) use panel::{Catalog, Panel};

pub(crate) struct Playing {
    key: String,
    channel: String,
    preview: bool,
    cancel: Arc<AtomicBool>,
}
impl Drop for Playing {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

enum Artwork {
    Svg(&'static [u8]),
    Apng(&'static [u8]),
}

struct StandardSticker {
    art: Artwork,
    image: OnceLock<Option<Arc<gpui::RenderImage>>>,
    requested: AtomicBool,
}

macro_rules! sticker {
    ($kind:ident, $file:literal) => {
        StandardSticker {
            art: Artwork::$kind(include_bytes!(concat!(env!("JUBBIO_SHARED_SRC"), "/data/stickers/", $file))),
            image: OnceLock::new(),
            requested: AtomicBool::new(false),
        }
    };
}

// The catalog uses stable IDs starting at one. Keep the original APNG for the clipboard.
static STANDARD: [StandardSticker; 15] = [
    sticker!(Svg, "1.svg"),
    sticker!(Svg, "2.svg"),
    sticker!(Svg, "3.svg"),
    sticker!(Svg, "4.svg"),
    sticker!(Svg, "5.svg"),
    sticker!(Svg, "6.svg"),
    sticker!(Svg, "7.svg"),
    sticker!(Svg, "8.svg"),
    sticker!(Apng, "9.png"),
    sticker!(Apng, "10.png"),
    sticker!(Apng, "11.png"),
    sticker!(Apng, "12.png"),
    sticker!(Apng, "13.png"),
    sticker!(Apng, "14.png"),
    sticker!(Apng, "15.png"),
];

impl Sticker {
    pub(crate) fn source_guild(&self) -> Option<&str> {
        self.source_guild_id.as_deref().or(self.guild_id.as_deref()).filter(|id| !id.is_empty())
    }

    fn external_to(&self, guild: Option<&str>) -> bool {
        self.source_guild().zip(guild).is_some_and(|(source, target)| source != target)
    }

    pub(crate) fn bundled(&self) -> bool {
        self.standard && standard(&self.id).is_some()
    }

    fn official(&self) -> bool {
        self.standard && !self.pack_id.is_empty() && (self.id.starts_with("pack:") || self.id.starts_with("u:"))
    }
}

fn standard(id: &str) -> Option<&'static StandardSticker> {
    let id = if id.starts_with("u:") { id.split(':').nth(2)? } else { id };
    STANDARD.get(id.parse::<usize>().ok()?.checked_sub(1)?)
}

impl StandardSticker {
    fn decode(&self) -> Option<Arc<gpui::RenderImage>> {
        use image::AnimationDecoder;
        let mut frames = match self.art {
            Artwork::Apng(bytes) => {
                let decoder = image::codecs::png::PngDecoder::new(std::io::Cursor::new(bytes)).ok()?;
                decoder.apng().ok()?.into_frames().collect_frames().ok()?
            }
            Artwork::Svg(bytes) => vec![image::Frame::new(crate::media::rasterize_svg(bytes, 320)?)],
        };
        for frame in &mut frames {
            for pixel in frame.buffer_mut().chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
        }
        Some(Arc::new(gpui::RenderImage::new(frames)))
    }

    fn picture(&'static self, cx: &mut gpui::App) -> Option<Arc<gpui::RenderImage>> {
        if let Some(image) = self.image.get() {
            return image.clone();
        }
        if matches!(self.art, Artwork::Svg(_)) {
            return self.image.get_or_init(|| self.decode()).clone();
        }
        // Opening the picker can request several complete animations in one paint.
        if !self.requested.swap(true, Ordering::Relaxed) {
            let work = cx.background_executor().spawn(async move {
                self.image.get_or_init(|| self.decode());
            });
            cx.spawn(async move |cx| {
                work.await;
                let _ = cx.update(|cx| cx.refresh_windows());
            }).detach();
        }
        None
    }
}

fn sticker_sound(item: &Sticker, allow_personal: bool) -> Option<String> {
    if allow_personal || item.guild_id.is_some() || item.official() {
        item.sound_url.clone().filter(|url| !url.is_empty())
    } else {
        None
    }
}

pub(crate) fn standard_png(id: &str) -> Option<Vec<u8>> {
    let mut rgba = match standard(id)?.art {
        Artwork::Apng(bytes) => return Some(bytes.to_vec()),
        Artwork::Svg(bytes) => crate::media::rasterize_svg(bytes, 320)?,
    };
    // The SVG rasterizer uses premultiplied alpha. PNG stores straight alpha.
    for pixel in rgba.chunks_exact_mut(4) {
        let a = u32::from(pixel[3]);
        if (1..255).contains(&a) {
            for c in &mut pixel[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    rgba.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

impl HomeView {
    pub(crate) fn copy_sticker(&mut self, item: Sticker, cx: &mut Context<Self>) {
        if !item.bundled() {
            self.copy_remote_image(item.image_url, None, cx);
            return;
        }
        let generation = self.realtime.generation;
        #[cfg(debug_assertions)]
        let original = standard(&item.id).map(|sticker| &sticker.art);
        let work = cx.background_spawn(async move { standard_png(&item.id) });
        cx.spawn(async move |this, cx| {
            let png = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                if let Some(bytes) = png {
                    let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes);
                    cx.write_to_clipboard(gpui::ClipboardItem::new_image(&image));
                    #[cfg(debug_assertions)]
                    if crate::bench::requested().as_deref() == Some("stickers") {
                        if let Some(Artwork::Apng(bytes)) = original {
                            crate::bench::verify_sticker_copy(cx, bytes);
                        }
                    }
                    this.toast(crate::auth::ToastKind::Success, tr("chat.imageCopied"), "", cx);
                } else {
                    this.toast(crate::auth::ToastKind::Error, tr("chat.copyFailed"), "", cx);
                }
            });
        }).detach();
    }

    pub(crate) fn sticker_art(&mut self, item: &Sticker, side: u32, key: &str, cx: &mut Context<Self>) -> AnyElement {
        // GPUI samples animations only inside the current paint clip. The
        // shared stream stops filling its frame buffer once it leaves view.
        let image = if item.bundled() {
            standard(&item.id).and_then(|sticker| sticker.picture(cx))
        } else {
            let url = if side < 160 && !item.preview_url.is_empty() {
                &item.preview_url
            } else {
                &item.image_url
            };
            if item.animated {
                self.images.get_fit_animated(url, side, cx)
            } else {
                self.images.get_fit(url, side, cx)
            }
        };
        if let Some(picture) = image {
            crate::media::picture(picture, format!("sticker-{key}-{}", item.id))
                .play_during_scroll()
                .size(px(side as f32))
                .object_fit(gpui::ObjectFit::Contain)
                .into_any_element()
        } else {
            div().size(px(side as f32)).flex().items_center().justify_center()
                .text_color(Theme::text_muted())
                .child(if item.name.is_empty() { tr("stickers.unavailable").to_string() } else { item.name.clone() })
                .into_any_element()
        }
    }

    fn favorite_button(&self, item: &Sticker, group: SharedString, cx: &mut Context<Self>) -> AnyElement {
        let saved = self.message_ui.sticker_prefs.saved(&item.id);
        let target = item.clone();
        let tip = tr(if saved { "stickers.favoriteRemove" } else { "stickers.favoriteAdd" });
        div().id(SharedString::from(format!("favorite-{group}")))
            .absolute().top(px(4.0)).right(px(4.0))
            .size(px(26.0)).rounded_full().bg(gpui::rgba(0x111115dd))
            .flex().items_center().justify_center().cursor_pointer()
            .simple_tooltip(format!("favorite-tip-{group}"), tip)
            .when(!saved, |d| d.opacity(0.0).group_hover(group, |s| s.opacity(1.0)))
            .child(icon("icons/solar-heart-bold.svg", 15.0, if saved { gpui::rgb(0xf87171) } else { gpui::rgb(0xffffff) }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.favorite_sticker(target.clone(), cx);
            })).into_any_element()
    }

    fn sticker_audio_button(
        &self,
        key: String,
        channel: String,
        sound: String,
        preview: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let playing = self.message_ui.sticker_audio.as_ref().is_some_and(|p| p.key == key);
        let glyph = if playing {
            "icons/solar-volume-loud-bold.svg"
        } else {
            "icons/solar-volume-cross-bold.svg"
        };
        div()
            .id(SharedString::from(format!("audio-{key}")))
            .absolute().right(px(4.0)).bottom(px(4.0))
            .size(px(if preview { 26.0 } else { 32.0 }))
            .flex().items_center().justify_center().rounded_full()
            .bg(gpui::rgba(0x111115ed))
            .border_1().border_color(gpui::rgba(0xffffff33))
            .cursor_pointer()
            .simple_tooltip(
                format!("audio-tip-{key}"),
                tr(if playing { "stickers.mute" } else { "stickers.unmute" }),
            )
            .child(icon(glyph, if preview { 15.0 } else { 18.0 }, if playing { Theme::accent_primary() } else { gpui::white().into() }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_sticker_audio(key.clone(), channel.clone(), sound.clone(), preview, cx);
            })).into_any_element()
    }

    pub(crate) fn stop_inactive_sticker(&mut self) {
        if self
            .message_ui
            .sticker_audio
            .as_ref()
            .is_some_and(|a| {
                self.open_scope().is_none_or(|(_, channel)| channel != a.channel)
                    || (a.preview && self.message_ui.emoji_picker.as_ref()
                        .is_none_or(|p| p.mode != super::emoji_picker::Mode::Stickers))
            })
        {
            self.message_ui.sticker_audio = None;
        }
    }

    fn toggle_sticker_audio(&mut self, key: String, channel: String, source: String, preview: bool, cx: &mut Context<Self>) {
        let previous = self.message_ui.sticker_audio.take();
        let stop = previous.as_ref().is_some_and(|p| p.key == key);
        drop(previous);
        cx.notify();
        if stop {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.message_ui.sticker_audio = Some(Playing {
            key,
            channel,
            preview,
            cancel: cancel.clone(),
        });
        let token = cancel.clone();
        let play = cx.background_spawn(async move { crate::voice::soundboard::play_sticker(source, &token) });
        cx.spawn(async move |this, cx| {
            let ok = play.await.is_some();
            let _ = this.update(cx, |this, cx| {
                if this
                    .message_ui
                    .sticker_audio
                    .as_ref()
                    .is_some_and(|p| Arc::ptr_eq(&p.cancel, &cancel))
                {
                    this.message_ui.sticker_audio = None;
                    if !ok {
                        this.toast(crate::auth::ToastKind::Error, tr("stickers.soundFailed"), "", cx);
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn message_stickers(&mut self, message: &Message, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.message_ui.read_only {
            if let Some(key) = links::pack_link_token(&message.content) {
                return Some(div().id(SharedString::from(format!("open-pack-{}",message.id)))
                    .flex().items_center().gap(px(8.0)).rounded(px(10.0)).p(px(10.0))
                    .bg(Theme::accent_subtle()).text_color(Theme::accent_primary_text()).cursor_pointer()
                    .child(icon("icons/solar-layers-bold-duotone.svg",18.0,Theme::accent_primary_text()))
                    .child(tr("stickers.previewPack")).on_click(cx.listener(move |this,_,_,cx|{
                        this.open_shared_pack(key.clone(),cx);
                    })).into_any_element())
            }
        }
        let forwarded;
        let items = if message.sticker_items.is_empty() {
            forwarded =
                serde_json::from_value::<Vec<Sticker>>(message.forwarded_from.as_ref()?.get("sticker_items")?.clone())
                    .ok()?;
            &forwarded
        } else {
            &message.sticker_items
        };
        if items.is_empty() { return None; }
        self.ensure_sticker_preferences(false, cx);
        let mut row = div().flex().flex_wrap().gap(px(4.0));
        for item in items.iter().take(3) {
            let key = format!("{}-{}", message.id, item.id);
            let content = self.sticker_art(item, 160, &key, cx);
            let group = SharedString::from(format!("msg-sticker-{key}"));
            let mut card = div().group(group.clone())
                .relative()
                .flex_none()
                .size(px(160.0))
                .child(content);
            if !self.message_ui.read_only {
                card = card.child(self.favorite_button(item, group, cx));
                if let Some(key) = links::pack_token(&item.pack_link) {
                    card = card.child(div().id(SharedString::from(format!("pack-{}-{}",message.id,item.id)))
                        .absolute().bottom(px(4.0)).left(px(4.0)).p(px(6.0)).rounded_full()
                        .bg(Theme::surface_inset()).cursor_pointer()
                        .simple_tooltip(format!("pack-tip-{}-{}",message.id,item.id),tr("stickers.previewPack"))
                        .child(icon("icons/solar-layers-bold-duotone.svg",16.0,Theme::text_secondary()))
                        .on_click(cx.listener(move |this,_,_,cx|{
                            cx.stop_propagation();
                            this.open_shared_pack(key.clone(),cx);
                        })));
                }
            }
            if !self.message_ui.read_only && (items.len() > 1 || message.sticker_items.is_empty()) {
                let target = item.clone();
                let message = message.clone();
                card = card.on_mouse_down(gpui::MouseButton::Right, cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.show_targeted_message_menu(message.clone(), Some(target.clone()), None, e.position, window, cx);
                }));
            }
            if !self.message_ui.read_only {
                if let Some(sound) = sticker_sound(item, message.guild_id.is_empty()) {
                    card = card.child(self.sticker_audio_button(key, message.channel_id.clone(), sound, false, cx));
                }
            }
            row = row.child(card);
        }
        Some(row.into_any_element())
    }
}

#[test]
fn sticker_official_snapshot_uses_versioned_remote_media() {
    let json = r#"{"id":"pack:mood:wave","standard":true,"pack_id":"mood","pack_name":"Mood","pack_version":2,"image_url":"https://cdn.example/stickers/packs/mood/v2/wave.webp","sound_url":"https://cdn.example/stickers/packs/mood/v2/wave.wav"}"#;
    let row: Sticker = serde_json::from_str(json).unwrap();
    assert!(row.official() && !row.bundled());
    assert_eq!(sticker_sound(&row, false), row.sound_url);
    assert_eq!(serde_json::to_value(&row).unwrap()["pack_version"], 2);
    assert!(Sticker { id: "9".into(), standard: true, ..Default::default() }.bundled());
    assert!(!Sticker { id: "klipy:9".into(), standard: true, ..Default::default() }.bundled());
}

#[test]
fn sticker_audio_is_available_for_guild_videos_and_personal_dms() {
    let groove = Sticker { id: "9".into(), standard: true, ..Default::default() };
    let personal = Sticker { id: "19".into(), sound_url: Some("https://example.org/sound.wav".into()), ..Default::default() };
    let guild = Sticker { guild_id: Some("25".into()), ..personal.clone() };
    for dm in [true, false] {
        assert_eq!(sticker_sound(&guild, dm), guild.sound_url);
        assert!(sticker_sound(&groove, dm).is_none());
        assert_eq!(sticker_sound(&personal, dm).is_some(), dm);
        assert!(sticker_sound(&Sticker::default(), dm).is_none());
    }
}

#[test]
fn standard_sticker_artwork_loads() {
    let counts = [1, 1, 1, 1, 1, 1, 1, 1, 24, 12, 24, 24, 24, 24, 12];
    assert_eq!(STANDARD.len(), counts.len());
    for (i, frames) in counts.into_iter().enumerate() {
        let id = (i + 1).to_string();
        let item = standard(&id).unwrap();
        assert_eq!(item.decode().unwrap().frame_count(), frames, "sticker {id}");
        if let Artwork::Apng(bytes) = item.art {
            assert_eq!(standard_png(&id).unwrap(), bytes);
        }
    }
    assert!(standard("0").is_none());
    assert!(standard("klipy:1").is_none());
}

#[gpui::test]
fn animated_sticker_is_cached_after_background_decode(cx: &mut gpui::TestAppContext) {
    let sticker = standard("10").unwrap();
    cx.update(|cx| { sticker.picture(cx); });
    cx.run_until_parked();
    cx.update(|cx| {
        let picture = sticker.picture(cx).unwrap();
        assert_eq!(picture.frame_count(), 12);
        assert!(Arc::ptr_eq(&picture, &sticker.picture(cx).unwrap()));
    });
}

#[gpui::test]
fn sticker_copy_retains_every_frame(cx: &mut gpui::TestAppContext) {
    use gpui::AppContext as _;
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    let home = cx.new(|cx| HomeView::create(cx, false));
    home.update(cx, |this, cx| {
        this.copy_sticker(
            Sticker {
                id: "9".into(),
                standard: true,
                animated: true,
                ..Default::default()
            },
            cx,
        );
    });
    cx.run_until_parked();
    let clipboard = cx.read_from_clipboard().expect("copied sticker");
    let expected = standard_png("9").unwrap();
    assert!(clipboard.entries().iter().any(|entry| matches!(
        entry, gpui::ClipboardEntry::Image(image) if image.bytes == expected
    )));
}
