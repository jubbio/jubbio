//! Render visible artwork on a worker. The exported PNG never contains canvas
//! controls, local hiding metadata, drafts, or remote URLs.
use super::*;
use crate::{
    app_api::{ApiError, AppApi},
    rest::Upload,
};
use resvg::tiny_skia as sk;
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Export {
    Save,
    Copy,
    Send,
    Link,
}

pub(crate) fn send_png(api: &AppApi, guild: Option<&str>, channel: &str, png: &[u8]) -> Result<(), ApiError> {
    let files = Some(vec![Upload::new("Tuval.png", "image/png", png.to_vec())]);
    let nonce = Some(board::uid());
    match guild {
        Some(guild) => crate::rest::message::send_channel_message(
            api,
            guild,
            channel,
            &crate::rest::message::SendMessagePayload {
                files,
                nonce,
                ..Default::default()
            },
        ),
        None => crate::rest::dm::send_dm_to_channel(
            api,
            channel,
            &crate::rest::dm::SendDMToChannelPayload {
                files,
                nonce,
                ..Default::default()
            },
        ),
    }
    .map(|_| ())
}

fn ink(rgb: u32, opacity: u8) -> sk::Paint<'static> {
    let mut paint = sk::Paint::default();
    paint.set_color_rgba8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, opacity);
    paint
}
fn path(item: &Item) -> Option<sk::Path> {
    let mut b = sk::PathBuilder::new();
    for seg in art::shape(item) {
        match seg {
            art::Segment::Start((x, y)) => b.move_to(x, y),
            art::Segment::Line((x, y)) => b.line_to(x, y),
            art::Segment::Cubic((x1, y1), (x2, y2), (x, y)) => b.cubic_to(x1, y1, x2, y2, x, y),
            art::Segment::Close => b.close(),
        }
    }
    b.finish()
}

struct Glyph<'a> {
    path: &'a mut sk::PathBuilder,
    x: f32,
    y: f32,
    scale: f32,
}
impl ttf_parser::OutlineBuilder for Glyph<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.x + x * self.scale, self.y - y * self.scale);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.x + x * self.scale, self.y - y * self.scale);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.path.quad_to(
            self.x + x1 * self.scale,
            self.y - y1 * self.scale,
            self.x + x * self.scale,
            self.y - y * self.scale,
        );
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.path.cubic_to(
            self.x + x1 * self.scale,
            self.y - y1 * self.scale,
            self.x + x2 * self.scale,
            self.y - y2 * self.scale,
            self.x + x * self.scale,
            self.y - y * self.scale,
        );
    }
    fn close(&mut self) {
        self.path.close();
    }
}

fn text(out: &mut sk::Pixmap, item: &Item, transform: sk::Transform, emoji: &HashMap<&str, sk::Pixmap>) -> Option<()> {
    use unicode_segmentation::UnicodeSegmentation;
    let note = item.kind == Kind::Note;
    let fonts = art::faces(&item.font);
    let pad = if note { 14. } else { 0. };
    let size = item.size as f32;
    let color = ink(if note { 0x24222a } else { color(&item.color)? }, 255);
    for (n, line) in art::rows(item).into_iter().enumerate() {
        let mut x = item.x as f32 + pad;
        let y = item.y as f32 + pad + size + n as f32 * size * 1.3;
        let mut path = sk::PathBuilder::new();
        for cluster in line.graphemes(true) {
            if let Some(pix) = emoji.get(cluster) {
                let placement = transform
                    .pre_translate(x, y - size)
                    .pre_scale(size / pix.width() as f32, size / pix.height() as f32);
                out.draw_pixmap(
                    0,
                    0,
                    pix.as_ref(),
                    &sk::PixmapPaint {
                        quality: sk::FilterQuality::Bilinear,
                        ..Default::default()
                    },
                    placement,
                    None,
                );
                x += size;
                continue;
            }
            for c in cluster.chars() {
                let Some((font, id)) = fonts.iter().find_map(|font| font.glyph_index(c).map(|id| (font, id))) else {
                    x += size * 0.58;
                    continue;
                };
                let scale = size / font.units_per_em() as f32;
                font.outline_glyph(
                    id,
                    &mut Glyph {
                        path: &mut path,
                        x,
                        y,
                        scale,
                    },
                );
                x += font.glyph_hor_advance(id).unwrap_or_default() as f32 * scale;
            }
        }
        if let Some(path) = path.finish() {
            out.fill_path(&path, &color, sk::FillRule::Winding, transform, None);
        }
    }
    Some(())
}

enum Image {
    Asset(Arc<Vec<u8>>),
    Emoji(Arc<gpui::RenderImage>),
}
impl Image {
    fn pixmap(&self) -> Option<sk::Pixmap> {
        let (w, h, mut pixels) = match self {
            Self::Asset(bytes) => {
                let image = image::load_from_memory(bytes).ok()?.into_rgba8();
                (image.width(), image.height(), image.into_raw())
            }
            Self::Emoji(img) => {
                let size = img.size(0);
                let mut pixels = img.as_bytes(0)?.to_vec();
                for p in pixels.chunks_exact_mut(4) {
                    p.swap(0, 2);
                }
                (u32::from(size.width), u32::from(size.height), pixels)
            }
        };
        for p in pixels.chunks_exact_mut(4) {
            let alpha = u16::from(p[3]);
            for b in &mut p[..3] {
                *b = ((u16::from(*b) * alpha + 127) / 255) as u8;
            }
        }
        sk::Pixmap::from_vec(pixels, sk::IntSize::from_wh(w, h)?)
    }
}
struct Artwork {
    items: Vec<Item>,
    images: HashMap<String, Image>,
}
impl Artwork {
    fn capture(p: &Panel, cx: &mut gpui::App) -> Option<Self> {
        if p.busy() || p.images.preparing() || p.gesture.is_some() || p.typing.is_some() {
            return None;
        }
        let items = p.visible();
        if items.is_empty() {
            return None;
        }
        let mut images = HashMap::new();
        for o in &items {
            if o.kind == Kind::Image {
                images.insert(o.id.clone(), Image::Asset(p.images.bytes(&o.asset)?));
            } else if art::is_emoji(o) {
                images.insert(o.id.clone(), Image::Emoji(art::emoji_image(o, cx)?));
            } else if o.kind.text() {
                use unicode_segmentation::UnicodeSegmentation;
                for cluster in o.text.graphemes(true).filter(|s| art::inline_emoji(s)) {
                    // Document ids are restricted to ASCII. An emoji cluster
                    // cannot collide with an image or standalone item id.
                    if !images.contains_key(cluster) {
                        let image = crate::chat::emoji_picker::sprites::sprite_image(cluster, true, cx)?;
                        images.insert(cluster.to_owned(), Image::Emoji(image));
                    }
                }
            }
        }
        Some(Self { items, images })
    }
    fn png(self) -> Option<Vec<u8>> {
        let bounds = Rect::bounds(&self.items)?;
        let mut inline = HashMap::new();
        for (key, image) in self.images.iter().filter(|(id, _)| !id.is_ascii()) {
            inline.insert(key.as_str(), image.pixmap()?);
        }
        let (w, h) = ((bounds.w + 128) as f32, (bounds.h + 128) as f32);
        let s = 2f32.min(4096. / w.max(h));
        let (dx, dy) = ((64 - bounds.x) as f32 * s, (64 - bounds.y) as f32 * s);
        let transform = sk::Transform::from_row(s, 0., 0., s, dx, dy);
        let mut out = sk::Pixmap::new((w * s).round() as u32, (h * s).round() as u32)?;
        out.fill(sk::Color::from_rgba8(250, 250, 250, 255));
        for o in &self.items {
            if let Some(image) = self.images.get(&o.id) {
                let pix = image.pixmap()?;
                let (x, y, w, h) = art::item_rect(o);
                let scale = sk::Transform::from_row(
                    w * s / pix.width() as f32,
                    0.,
                    0.,
                    h * s / pix.height() as f32,
                    dx + x * s,
                    dy + y * s,
                );
                out.draw_pixmap(
                    0,
                    0,
                    pix.as_ref(),
                    &sk::PixmapPaint {
                        quality: sk::FilterQuality::Bilinear,
                        ..Default::default()
                    },
                    scale,
                    None,
                );
                continue;
            }
            let paint = ink(color(&o.color)?, if o.kind == Kind::Marker { 92 } else { 255 });
            if o.kind == Kind::Note {
                let shape = path(o)?;
                let shadow = sk::Transform::from_row(s, 0., 0., s, dx, dy + 3. * s);
                out.fill_path(&shape, &ink(0x191a28, 25), sk::FillRule::Winding, shadow, None);
                out.fill_path(&shape, &paint, sk::FillRule::Winding, transform, None);
                let mut fold = sk::PathBuilder::new();
                let (r, b) = ((o.x + o.w) as f32, (o.y + o.h) as f32);
                fold.move_to(r, b - 16.);
                fold.line_to(r, b);
                fold.line_to(r - 16., b);
                fold.close();
                out.fill_path(&fold.finish()?, &ink(0, 25), sk::FillRule::Winding, transform, None);
            }
            if o.kind.text() {
                text(&mut out, o, transform, &inline)?;
                continue;
            }
            if o.kind.path() && o.points.len() == 1 {
                let (x, y) = path_points(o).next()?;
                let dot = sk::PathBuilder::from_circle(x, y, o.size as f32 / 2.)?;
                out.fill_path(&dot, &paint, sk::FillRule::Winding, transform, None);
                continue;
            }
            let path = path(o)?;
            if o.filled && !o.kind.path() {
                out.fill_path(&path, &paint, sk::FillRule::Winding, transform, None);
            }
            let stroke = sk::Stroke {
                width: o.size as f32,
                line_cap: sk::LineCap::Round,
                line_join: sk::LineJoin::Round,
                ..Default::default()
            };
            out.stroke_path(&path, &paint, &stroke, transform, None);
        }
        out.encode_png().ok()
    }
}

impl HomeView {
    pub(crate) fn tuval_target_allowed(&self, guild: &str, channel: &crate::app_api::Channel) -> bool {
        matches!(
            channel.channel_type.as_str(),
            "text" | "announcement" | "thread" | "news"
        ) && [
            crate::permissions::VIEW_CHANNEL,
            crate::chat::message_policy::SEND_MESSAGES,
            1 << 15,
        ]
        .into_iter()
        .all(|bit| self.room_mask(guild, channel, bit))
    }
    pub(crate) fn tuval_forward_active(&self, token: u64) -> bool {
        self.guild_shared.as_ref().is_some_and(|p| {
            p.token == token && !p.revalidating && p.data.is_some() && self.shared_scope_valid(&p.scope)
        })
    }
    pub(super) fn tuval_export(&mut self, mode: Export, cx: &mut Context<Self>) {
        let Some(p) = self
            .guild_shared
            .as_mut()
            .filter(|p| !p.exporting && p.menu == Some(Menu::Share))
        else {
            return;
        };
        let Some(b) = &p.data else { return };
        if mode == Export::Link && !b.access.attach {
            return;
        }
        if mode == Export::Link {
            if let Some(link) = &p.link {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(link.clone()));
                p.error = Some("common.copied");
                cx.notify();
                return;
            }
        }
        let Some(artwork) = Artwork::capture(p, cx) else {
            p.error = Some("tuval.exportFailed");
            cx.notify();
            return;
        };
        let token = p.token;
        let revision = b.revision;
        let share_epoch = next_request_epoch();
        p.share_epoch = share_epoch;
        p.exporting = true;
        p.error = None;
        cx.notify();
        let render = cx.background_spawn(async move { artwork.png() });
        cx.spawn(async move |this, cx| {
            let bytes = render.await;
            let _ = this.update(cx, |this, cx| {
                if !this.tuval_forward_active(token) {
                    return;
                }
                let Some(p) = this.guild_shared.as_mut().filter(|p| p.share_epoch == share_epoch) else {
                    return;
                };
                p.exporting = false;
                if p.menu != Some(Menu::Share) {
                    return;
                }
                if p.data.as_ref().is_none_or(|b| b.revision != revision) {
                    p.error = Some("roomActivities.conflict");
                    cx.notify();
                    return;
                }
                let Some(bytes) = bytes else {
                    p.error = Some("tuval.exportFailed");
                    cx.notify();
                    return;
                };
                cx.notify();
                match mode {
                    Export::Copy => {
                        let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes);
                        cx.write_to_clipboard(gpui::ClipboardItem::new_image(&image));
                        p.error = Some("tuval.copied");
                    }
                    Export::Save => {
                        let home = crate::platform::home().unwrap_or_default();
                        let downloads = home.join("Downloads");
                        let directory = if downloads.is_dir() { downloads } else { home };
                        let choose = cx.prompt_for_new_path(&directory, Some("Tuval.png"));
                        cx.spawn(async move |this, cx| {
                            let Ok(Ok(Some(mut path))) = choose.await else { return };
                            if !this
                                .update(cx, |this, _| {
                                    this.tuval_forward_active(token)
                                        && this.guild_shared.as_ref().is_some_and(|p| p.share_epoch == share_epoch)
                                })
                                .unwrap_or(false)
                            {
                                return;
                            }
                            if path.extension().is_none() {
                                path.set_extension("png");
                            }
                            let work = cx.background_spawn(async move { std::fs::write(&path, bytes).map(|_| path) });
                            let result = work.await;
                            let _ = this.update(cx, |this, cx| {
                                let Some(p) = this
                                    .guild_shared
                                    .as_mut()
                                    .filter(|p| p.token == token && p.share_epoch == share_epoch)
                                else {
                                    return;
                                };
                                match result {
                                    Ok(path) => {
                                        p.close_menu();
                                        crate::platform::reveal(&path);
                                    }
                                    Err(_) => p.error = Some("tuval.exportFailed"),
                                }
                                cx.notify();
                            });
                        })
                        .detach();
                    }
                    Export::Link => {
                        if bytes.len() > MAX_IMAGE || p.data.as_ref().is_none_or(|b| !b.access.attach) {
                            p.error = Some("tuval.linkFailed");
                            return;
                        }
                        let scope = p.scope.clone();
                        p.exporting = true;
                        this.run_in_background(
                            move |api| {
                                api.board_binary(&scope.guild, &scope.room, None, Some(bytes))?
                                    .json::<Value>()
                            },
                            move |this, result, cx| {
                                let Some(p) = this
                                    .guild_shared
                                    .as_mut()
                                    .filter(|p| p.token == token && p.share_epoch == share_epoch)
                                else {
                                    return;
                                };
                                p.exporting = false;
                                let url = result
                                    .ok()
                                    .and_then(|data| data["url"].as_str().map(str::to_owned))
                                    .filter(|url| {
                                        reqwest::Url::parse(url)
                                            .is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some())
                                    });
                                if p.data
                                    .as_ref()
                                    .is_none_or(|b| !b.access.attach || b.revision != revision)
                                {
                                    p.error = Some("roomActivities.conflict");
                                } else if url.is_none() {
                                    p.error = Some("tuval.linkFailed");
                                } else {
                                    p.link = url;
                                }
                                cx.notify();
                            },
                            cx,
                        );
                    }
                    Export::Send => {
                        let mut state = crate::forward_dialog::ForwardState::new(
                            p.scope.guild.clone(),
                            p.scope.room.clone(),
                            String::new(),
                            tr("roomActivities.draw").to_string(),
                            None,
                            "Tuval.png".into(),
                            false,
                            vec![],
                            cx,
                        );
                        state.tuval = Some((token, Arc::new(bytes)));
                        p.close_menu();
                        this.forward = Some(state);
                    }
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clean_png_has_fit_padding_and_no_selection_or_grid() {
        let item = Item {
            id: "a".into(),
            kind: Kind::Rect,
            x: -30,
            y: 40,
            w: 100,
            h: 40,
            size: 2,
            color: "#16a477".into(),
            filled: true,
            ..Default::default()
        };
        let bytes = Artwork {
            items: vec![item],
            images: HashMap::new(),
        }
        .png()
        .unwrap();
        let image = image::load_from_memory(&bytes).unwrap().into_rgba8();
        assert_eq!(image.dimensions(), (456, 336));
        assert_eq!(image.get_pixel(3, 3).0, [250, 250, 250, 255]);
        assert_eq!(image.get_pixel(220, 160).0, [22, 164, 119, 255]);
    }

    #[test]
    fn note_export_keeps_inline_emoji_and_never_splits_joined_sequences() {
        let mut note = Item {
            id: "note".into(),
            kind: Kind::Note,
            w: 160,
            h: 80,
            color: "#ffe48b".into(),
            size: 24,
            font: "sans".into(),
            text: "A🚀".into(),
            ..Default::default()
        };
        let bgra = image::RgbaImage::from_pixel(8, 8, image::Rgba([20, 40, 200, 255]));
        let glyph = Arc::new(gpui::RenderImage::new([image::Frame::new(bgra)]));
        let png = Artwork {
            items: vec![note.clone()],
            images: HashMap::from([("🚀".into(), Image::Emoji(glyph))]),
        }
        .png()
        .unwrap();
        let pixels = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(pixels.get_pixel(202, 180).0, [200, 40, 20, 255]);
        note.w = 30;
        note.text = "a👨🏽‍🚀ö".into();
        assert_eq!(art::rows(&note), ["a", "👨🏽‍🚀", "ö"]);
    }
}
