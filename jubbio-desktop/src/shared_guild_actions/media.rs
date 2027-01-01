//! Tuval's private media stays in memory. Only picker choices may cause a
//! credential-free remote request. Document objects can only refer to a digest.
use super::*;
use crate::app_api::stickers::Sticker;
use base64::{engine::general_purpose::STANDARD, Engine};
use gpui::RenderImage;
use image::{Frame, ImageFormat};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::{Cursor, Read},
    path::PathBuf,
    sync::Arc,
    time::Instant,
};

const MAX_BODY: usize = 8 << 20;
const UNDO_BYTES: usize = 24 << 20;
const DISPLAY_BYTES: usize = 96 << 20;
const MAX_PARALLEL: usize = 3;

pub(super) struct Asset {
    pub bytes: Arc<Vec<u8>>,
    image: Arc<RenderImage>,
    preview: Arc<RenderImage>,
    display_bytes: usize,
    size: (u32, u32),
    ends: Vec<u128>,
    start: Instant,
}
impl Asset {
    fn texture(&self, pending: bool) -> (Arc<RenderImage>, usize) {
        if pending {
            return (self.preview.clone(), 0);
        }
        let index = if self.ends.len() > 1 {
            let t = self.start.elapsed().as_millis() % self.ends.last().copied().unwrap_or(1);
            self.ends.partition_point(|&until| until <= t)
        } else {
            0
        };
        (self.image.clone(), index)
    }
    fn item(&self, hash: String, center: Point, max_side: i32) -> Item {
        let scale = (max_side as f32 / self.size.0.max(self.size.1) as f32).min(1.);
        let w = (self.size.0 as f32 * scale).round().max(1.) as i32;
        let h = (self.size.1 as f32 * scale).round().max(1.) as i32;
        Item {
            id: board::uid(),
            kind: Kind::Image,
            asset: hash,
            x: center.x - w / 2,
            y: center.y - h / 2,
            w,
            h,
            ..Default::default()
        }
    }
    fn release(self, cx: &mut gpui::App) {
        cx.defer(move |cx| {
            cx.drop_image(self.image, None);
            cx.drop_image(self.preview, None);
        });
    }
}
#[derive(Default)]
pub(super) struct Images {
    entries: HashMap<String, Asset>,
    order: VecDeque<String>,
    loading: HashSet<String>,
    pub failed: HashSet<String>,
    preparing: HashMap<u64, Vec<(Sticker, Point, i32)>>,
}
impl Images {
    pub fn cancel_uploads(&mut self) {
        self.preparing.clear();
    }
    pub fn preparing(&self) -> bool {
        !self.preparing.is_empty()
    }
    pub fn texture(&self, id: &str, pending: bool) -> Option<(Arc<RenderImage>, usize)> {
        self.entries.get(id).map(|a| a.texture(pending))
    }
    pub fn bytes(&self, id: &str) -> Option<Arc<Vec<u8>>> {
        self.entries.get(id).map(|a| a.bytes.clone())
    }
    pub fn release(&mut self, cx: &mut gpui::App) {
        for (_, asset) in self.entries.drain() {
            asset.release(cx);
        }
        self.order.clear();
    }
    fn retain(&mut self, used: &HashSet<String>, cx: &mut gpui::App) {
        let mut unused = 0;
        self.order.retain(|id| self.entries.contains_key(id));
        for id in self.order.iter().rev() {
            if used.contains(id) {
                continue;
            }
            if let Some(asset) = self.entries.get(id) {
                unused += asset.bytes.len() + asset.display_bytes;
                if unused > UNDO_BYTES {
                    if let Some(old) = self.entries.remove(id) {
                        old.release(cx);
                    }
                }
            }
        }
        self.order.retain(|id| self.entries.contains_key(id));
        self.failed.retain(|id| used.contains(id));
    }
    fn add(&mut self, id: String, asset: Asset) {
        self.failed.remove(&id);
        if self.entries.contains_key(&id) {
            return;
        }
        self.order.push_back(id.clone());
        self.entries.insert(id, asset);
    }
    fn budget(&self, count: usize) -> usize {
        let allocated: usize = self.entries.values().map(|a| a.display_bytes).sum();
        let remaining = DISPLAY_BYTES.saturating_sub(allocated);
        (remaining / count.saturating_sub(self.entries.len()).max(MAX_PARALLEL)).clamp(64 << 10, 12 << 20)
    }
    pub fn with_uploads(&self, board: &Board, edit: &Edit, mut body: Value) -> Option<Value> {
        let mut images = serde_json::Map::new();
        let mut length = serde_json::to_vec(&body).ok()?.len() + 16;
        for o in edit.after.iter().filter(|o| o.kind == Kind::Image) {
            if board.objects.iter().any(|saved| saved.asset == o.asset) || images.contains_key(&o.asset) {
                continue;
            }
            if !board.access.attach || images.len() >= 12 {
                return None;
            }
            let bytes = self.bytes(&o.asset)?;
            length += bytes.len().div_ceil(3) * 4 + o.asset.len() + 6;
            if length > MAX_BODY {
                return None;
            }
            images.insert(o.asset.clone(), Value::String(STANDARD.encode(bytes.as_slice())));
        }
        body["images"] = Value::Object(images);
        Some(body)
    }
}

enum Input {
    Path(PathBuf),
    Bytes(Vec<u8>),
    Remote(String),
    Sticker(Sticker),
}

fn remote_allowed(url: &reqwest::Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port_or_known_default() == Some(443)
        && url.host_str().is_some_and(|host| {
            host == "cdn.jubbio.com"
                || host == "media.jubbio.com"
                || [
                    "klipy.com",
                    "klipy.co",
                    "tenor.com",
                    "giphy.com",
                    "b-cdn.net",
                    "bunny.net",
                ]
                .iter()
                .any(|suffix| host == *suffix || host.strip_suffix(suffix).is_some_and(|s| s.ends_with('.')))
        })
}
fn bounded_read(reader: impl Read) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take((MAX_IMAGE + 1) as u64).read_to_end(&mut bytes).ok()?;
    (1..=MAX_IMAGE).contains(&bytes.len()).then_some(bytes)
}
fn png(pixels: image::RgbaImage) -> Option<Vec<u8>> {
    let mut data = Cursor::new(vec![]);
    pixels.write_to(&mut data, ImageFormat::Png).ok()?;
    Some(data.into_inner())
}
fn input_bytes(input: Input) -> Option<Vec<u8>> {
    match input {
        Input::Path(path) => {
            if !path.is_file() {
                return None;
            }
            bounded_read(std::fs::File::open(path).ok()?)
        }
        Input::Bytes(bytes) => {
            if image::guess_format(&bytes).ok()? != ImageFormat::Bmp {
                return Some(bytes);
            }
            let dimensions = image::ImageReader::with_format(Cursor::new(&bytes), ImageFormat::Bmp)
                .into_dimensions()
                .ok()?;
            if !dimensions_valid(dimensions) {
                return None;
            }
            png(image::load_from_memory_with_format(&bytes, ImageFormat::Bmp)
                .ok()?
                .into_rgba8())
        }
        Input::Sticker(item) if item.bundled() => crate::chat::stickers::standard_png(&item.id),
        Input::Sticker(item) => input_bytes(Input::Remote(item.image_url)),
        Input::Remote(url) => {
            let url = reqwest::Url::parse(&url).ok()?;
            if !remote_allowed(&url) {
                return None;
            }
            let client = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(20))
                .referer(false)
                .redirect(reqwest::redirect::Policy::custom(|attempt| {
                    if attempt.previous().len() < 3 && remote_allowed(attempt.url()) {
                        attempt.follow()
                    } else {
                        attempt.stop()
                    }
                }))
                .build()
                .ok()?;
            let response = crate::http_log::LoggedSend::send_logged(client.get(url)).ok()?;
            if !response.status().is_success() || response.content_length().is_some_and(|len| len > MAX_IMAGE as u64) {
                return None;
            }
            let svg = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|s| s.starts_with("image/svg+xml"));
            let bytes = bounded_read(response)?;
            if !svg {
                return Some(bytes);
            }
            let mut rgba = crate::media::rasterize_svg(&bytes, 512)?;
            for p in rgba.chunks_exact_mut(4) {
                let a = u32::from(p[3]);
                if (1..255).contains(&a) {
                    for c in &mut p[..3] {
                        *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                    }
                }
            }
            png(rgba)
        }
    }
}
fn dimensions_valid((w, h): (u32, u32)) -> bool {
    (1..=8192).contains(&w) && (1..=8192).contains(&h) && w * h <= 16_777_216
}
fn prepare(bytes: Vec<u8>, expected: Option<&str>, budget: usize) -> Option<(String, Asset)> {
    if !(1..=MAX_IMAGE).contains(&bytes.len()) {
        return None;
    }
    let hash = format!("{:x}", Sha256::digest(&bytes));
    if expected.is_some_and(|s| s != hash) {
        return None;
    }
    let fmt = image::guess_format(&bytes).ok()?;
    if !matches!(
        fmt,
        ImageFormat::Png | ImageFormat::Gif | ImageFormat::WebP | ImageFormat::Jpeg
    ) {
        return None;
    }
    let size = image::ImageReader::with_format(Cursor::new(&bytes), fmt)
        .into_dimensions()
        .ok()?;
    if !dimensions_valid(size) {
        return None;
    }
    let mut frames = Vec::<Frame>::new();
    let mut ends = Vec::new();
    let mut duration = 0;
    let mut target = None;
    let mut push = |frame: Frame, animated: bool| {
        let delay = frame.delay();
        let (num, denom) = delay.numer_denom_ms();
        let millis = (num / denom.max(1)).max(20);
        let mut rgba = frame.into_buffer();
        // Keep the entire timeline under memory pressure. Rescale previously
        // composed frames as a group and reserve space for the upload preview.
        let side = if animated { 480.0_f32 } else { 1440.0_f32 };
        let (mut w, mut h) = *target.get_or_insert_with(|| {
            let scale = (side / rgba.width().max(rgba.height()) as f32).min(1.0);
            (
                (rgba.width() as f32 * scale).round().max(1.) as u32,
                (rgba.height() as f32 * scale).round().max(1.) as u32,
            )
        });
        let required = (frames.len() + 2) * w as usize * h as usize * 4;
        if required > budget {
            let scale = (budget as f32 / required as f32).sqrt() * if animated { 0.80 } else { 1.0 };
            w = ((w as f32 * scale).floor() as u32).max(1);
            h = ((h as f32 * scale).floor() as u32).max(1);
            target = Some((w, h));
            for old in &mut frames {
                let resized = image::imageops::resize(old.buffer(), w, h, image::imageops::FilterType::Triangle);
                *old = Frame::from_parts(resized, 0, 0, old.delay());
            }
        }
        if rgba.dimensions() != (w, h) {
            rgba = image::imageops::resize(&rgba, w, h, image::imageops::FilterType::Triangle);
        }
        for p in rgba.chunks_exact_mut(4) {
            p.swap(0, 2);
        }
        duration += u128::from(millis);
        ends.push(duration);
        frames.push(Frame::from_parts(rgba, 0, 0, delay));
    };
    if let Some(animation) = crate::media::animation::frames(Cursor::new(bytes.as_slice()), fmt).ok()? {
        // Bound decode work separately from display memory for huge canvases.
        let limit = (192 * 1024 * 1024 / (size.0 * size.1)).clamp(1, 1200) as usize;
        for frame in animation.take(limit) {
            push(frame.ok()?, true);
        }
    } else {
        push(
            Frame::new(image::load_from_memory_with_format(&bytes, fmt).ok()?.into_rgba8()),
            false,
        );
    }
    let mut dim = frames.first()?.buffer().clone();
    for p in dim.chunks_exact_mut(4) {
        p[3] = (u16::from(p[3]) * 65 / 100) as u8;
    }
    let display_bytes = dim.len() * (frames.len() + 1);
    let preview = Arc::new(RenderImage::new([Frame::new(dim)]));
    Some((
        hash,
        Asset {
            bytes: Arc::new(bytes),
            size,
            image: Arc::new(RenderImage::new(frames)),
            preview,
            display_bytes,
            ends,
            start: Instant::now(),
        },
    ))
}

impl HomeView {
    pub(crate) fn tuval_picker_active(&self, token: u64) -> bool {
        self.guild_shared.as_ref().is_some_and(|p| {
            p.token == token
                && !p.revalidating
                && !p.switching
                && p.data.as_ref().is_some_and(|b| b.access.write && b.access.attach)
                && self.shared_scope_valid(&p.scope)
        })
    }
    pub(crate) fn tuval_stickers_allowed(&self, external: bool) -> bool {
        let Some(p) = self.guild_shared.as_ref() else {
            return false;
        };
        let guild = &p.scope.guild;
        self.tuval_picker_active(p.token)
            && self.current_room(guild, &p.scope.room).is_some_and(|ch| {
                self.room_mask(guild, &ch, crate::permissions::SEND_STICKERS)
                    && (!external || self.room_mask(guild, &ch, crate::permissions::USE_EXTERNAL_STICKERS))
            })
    }
    pub(crate) fn tuval_external_emoji_allowed(&self) -> bool {
        let Some(p) = self.guild_shared.as_ref() else {
            return false;
        };
        self.tuval_picker_active(p.token)
            && self
                .current_room(&p.scope.guild, &p.scope.room)
                .is_some_and(|ch| self.room_mask(&p.scope.guild, &ch, crate::permissions::USE_EXTERNAL_EMOJIS))
    }
    pub(super) fn tuval_open_picker(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.guild_shared.as_ref() else { return };
        if !self.tuval_picker_active(p.token) {
            return;
        }
        if self
            .message_ui
            .emoji_picker
            .as_ref()
            .is_some_and(|picker| matches!(picker.source, Source::Tuval(_)))
        {
            self.close_emoji_picker(cx);
            return;
        }
        let anchor = crate::ui::anchor::bounds("tuval-media").unwrap_or_default();
        self.open_emoji_picker(
            Source::Tuval(p.token),
            crate::chat::emoji_picker::Mode::Gif,
            Some(p.scope.guild.clone()),
            p.scope.room.clone(),
            anchor,
            cx,
        );
    }
    pub(crate) fn tuval_gif(&mut self, token: u64, url: String, cx: &mut Context<Self>) {
        self.close_emoji_picker(cx);
        self.tuval_insert(token, vec![Input::Remote(url)], None, cx);
    }
    pub(crate) fn tuval_stickers(&mut self, token: u64, items: Vec<Sticker>, cx: &mut Context<Self>) {
        self.close_emoji_picker(cx);
        if items.iter().any(|item| item.available == Some(false)) {
            return;
        }
        let inputs = items.into_iter().map(Input::Sticker).collect();
        self.tuval_insert(token, inputs, None, cx);
    }
    pub(crate) fn tuval_emoji(&mut self, token: u64, emoji: String, cx: &mut Context<Self>) {
        if !self.tuval_picker_active(token) {
            return;
        }
        if let Some((id, animated, _)) =
            crate::chat::emoji::guild_emoji(&emoji).filter(|(_, _, end)| *end == emoji.len())
        {
            self.tuval_insert(
                token,
                vec![Input::Remote(crate::chat::emoji::guild_emoji_url(id, animated))],
                None,
                cx,
            );
            return;
        }
        let p = self.guild_shared.as_mut().unwrap();
        let mut item = Options::default().text(board::uid(), Kind::Text, p.camera.center());
        item.x -= 44;
        item.y -= 42;
        item.size = 64;
        item.w = 88;
        item.text = emoji;
        art::fit_text(&mut item);
        p.choose(Tool::Select);
        p.selected = vec![item.id.clone()];
        p.queue_edit(Edit::adding(vec![item]), Mode::Normal);
        self.tuval_flush(cx);
    }
    pub(super) fn tuval_upload(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &self.guild_shared else { return };
        let (token, at) = (p.token, p.camera.center());
        let picker = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("tuval.image").into()),
            filters: vec![(
                tr("dragDrop.images").into(),
                ["png", "jpeg", "jpg", "webp", "gif"]
                    .into_iter()
                    .map(Into::into)
                    .collect(),
            )],
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picker.await else { return };
            if let Some(path) = paths.into_iter().next() {
                let _ = this.update(cx, |this, cx| this.tuval_file_at(token, path, at, cx));
            }
        })
        .detach();
    }
    pub(super) fn tuval_file_at(&mut self, token: u64, path: PathBuf, at: Point, cx: &mut Context<Self>) {
        self.tuval_insert(token, vec![Input::Path(path)], Some(at), cx);
    }
    pub(super) fn tuval_paste(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &self.guild_shared else { return };
        let token = p.token;
        if !self.tuval_picker_active(token) {
            return;
        }
        let item = cx.read_from_clipboard();
        let data = item.as_ref().and_then(|item| {
            item.entries().iter().find_map(|entry| match entry {
                gpui::ClipboardEntry::Image(image) => Some(image.bytes.clone()),
                _ => None,
            })
        });
        #[cfg(windows)]
        let data = data.or_else(|| {
            if !cfg!(test) && item.as_ref().and_then(|i| i.text()).is_none_or(|t| t.is_empty()) {
                crate::chat::composer::windows_clipboard_bitmap()
            } else {
                None
            }
        });
        if let Some(bytes) = data {
            self.tuval_insert(token, vec![Input::Bytes(bytes)], None, cx);
        }
    }
    fn tuval_insert(&mut self, token: u64, inputs: Vec<Input>, at: Option<Point>, cx: &mut Context<Self>) {
        if !self.tuval_picker_active(token) || !(1..=3).contains(&inputs.len()) {
            return;
        }
        let p = self.guild_shared.as_mut().unwrap();
        if p.images.preparing.len() >= 3 {
            return;
        }
        p.choose(Tool::Select);
        let center = at.unwrap_or_else(|| p.camera.center());
        let task = next_request_epoch();
        let budget = p.images.budget(inputs.len());
        let n = inputs.len() as i32;
        let side = if n > 1 { 192 } else { 320 };
        let stickers = inputs
            .iter()
            .enumerate()
            .filter_map(|(i, input)| match input {
                Input::Sticker(s) => Some((
                    s.clone(),
                    Point::at(center.x + (2 * i as i32 + 1 - n) * (side + 14) / 2, center.y),
                    side,
                )),
                _ => None,
            })
            .collect();
        p.images.preparing.insert(task, stickers);
        p.error = None;
        cx.notify();
        let work = cx.background_spawn(async move {
            inputs
                .into_iter()
                .map(|input| prepare(input_bytes(input)?, None, budget))
                .collect::<Option<Vec<_>>>()
        });
        cx.spawn(async move |this, cx| {
            let files = work.await;
            let _ = this.update(cx, |this, cx| {
                let can_insert = this.tuval_picker_active(token);
                let Some(p) = this.guild_shared.as_mut().filter(|p| p.token == token) else {
                    return;
                };
                if p.images.preparing.remove(&task).is_none() {
                    return;
                }
                if !can_insert {
                    cx.notify();
                    return;
                }
                let Some(files) = files else {
                    p.error = Some("tuval.badImage");
                    cx.notify();
                    return;
                };
                let n = files.len() as i32;
                let side = if n > 1 { 192 } else { 320 };
                let mut items = Vec::new();
                for (i, (hash, asset)) in files.into_iter().enumerate() {
                    let position = Point::at(center.x + (2 * i as i32 + 1 - n) * (side + 14) / 2, center.y);
                    let item = asset.item(hash.clone(), position, side);
                    p.images.add(hash, asset);
                    items.push(item);
                }
                p.selected = items.iter().map(|o| o.id.clone()).collect();
                p.queue_edit(Edit::adding(items), Mode::Normal);
                this.tuval_flush(cx);
            });
        })
        .detach();
    }
    pub(super) fn tuval_sticker_previews(&mut self, p: &Panel, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut previews = Vec::new();
        let view = p.view.get();
        let scale = view.scale(p.camera);
        for (task, stickers) in &p.images.preparing {
            for (slot, (sticker, center, side)) in stickers.iter().enumerate() {
                let width = *side as f32 * scale;
                let left = view.width / 2. + (center.x as f32 - p.camera.x) * scale - width / 2.;
                let top = view.height / 2. + (center.y as f32 - p.camera.y) * scale - width / 2.;
                let key = format!("tuval-preparing-{task}-{slot}");
                previews.push(
                    div()
                        .absolute()
                        .left(px(left))
                        .top(px(top))
                        .size(px(width))
                        .opacity(0.65)
                        .child(self.sticker_art(sticker, width.round().max(1.) as u32, &key, cx))
                        .into_any_element(),
                );
            }
        }
        previews
    }
    pub(super) fn tuval_fetch_images(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.guild_shared.as_mut() else { return };
        if p.revalidating || p.data.is_none() {
            return;
        }
        let used: HashSet<_> = p
            .displayed()
            .into_iter()
            .filter(|o| o.kind == Kind::Image)
            .map(|o| o.asset)
            .collect();
        p.images.retain(&used, cx);
        let needed: Vec<_> = used
            .iter()
            .filter(|id| {
                !p.images.entries.contains_key(*id) && !p.images.loading.contains(*id) && !p.images.failed.contains(*id)
            })
            .take(MAX_PARALLEL.saturating_sub(p.images.loading.len()))
            .cloned()
            .collect();
        let token = p.token;
        let scope = p.scope.clone();
        let budget = p.images.budget(used.len());
        p.images.loading.extend(needed.iter().cloned());
        for id in needed {
            let scope = scope.clone();
            let expected = id.clone();
            self.run_in_background(
                move |api| {
                    let bytes = api
                        .board_binary(&scope.guild, &scope.room, Some(&expected), None)?
                        .bytes()?;
                    Ok(prepare(bytes, Some(&expected), budget).map(|(_, a)| a))
                },
                move |this, result, cx| {
                    let Some(p) = this.guild_shared.as_mut().filter(|p| p.token == token) else {
                        return;
                    };
                    p.images.loading.remove(&id);
                    match result {
                        Ok(Some(asset)) => p.images.add(id, asset),
                        Err(e) if matches!(e.status, Some(401 | 403)) => {
                            p.reset_editor(cx);
                            p.request = next_request_epoch();
                            p.error = Some("roomActivities.unavailable");
                            cx.notify();
                            return;
                        }
                        _ => {
                            p.images.failed.insert(id);
                        }
                    }
                    cx.notify();
                    this.tuval_fetch_images(cx);
                },
                cx,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uploads_are_hash_checked_and_inflight_alpha_is_transient() {
        let bytes = png(image::RgbaImage::from_pixel(4, 3, image::Rgba([25, 44, 99, 200]))).unwrap();
        assert!(prepare(bytes.clone(), Some(&"0".repeat(64)), 1 << 20).is_none());
        let (hash, a) = prepare(bytes, None, 1 << 20).unwrap();
        assert!(valid_asset(&hash));
        assert_eq!(a.preview.as_bytes(0).unwrap()[3], 130);
        assert_eq!(a.image.as_bytes(0).unwrap()[3], 200);
        assert_eq!(a.size, (4, 3));
        assert!(!dimensions_valid((8193, 100)));
        assert!(!dimensions_valid((5100, 5100)));
        assert!(dimensions_valid((4096, 4096)));
    }
    #[test]
    fn long_gif_retains_last_frame_and_delays_on_a_low_memory_board() {
        let mut bytes = vec![];
        image::codecs::gif::GifEncoder::new(&mut bytes)
            .encode_frames((0..48).map(|i| {
                let color = if i == 47 { [200, 40, 20, 255] } else { [12, 20, 72, 255] };
                Frame::from_parts(
                    image::RgbaImage::from_pixel(64, 64, image::Rgba(color)),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(30, 1),
                )
            }))
            .unwrap();
        let (_, asset) = prepare(bytes.clone(), None, 64 << 10).unwrap();
        assert_eq!(asset.image.frame_count(), 48);
        assert_eq!(asset.ends.last(), Some(&(48 * 30)));
        assert_eq!(&asset.image.as_bytes(47).unwrap()[..4], &[20, 40, 200, 255]);
        assert_eq!(asset.bytes.as_ref(), &bytes);
        assert!(asset.display_bytes <= 64 << 10);
    }

    #[test]
    fn only_known_picker_origins_and_https_may_supply_bytes() {
        for url in [
            "http://cdn.jubbio.com/x.png",
            "https://nottenor.com/x.gif",
            "https://127.0.0.1/test",
            "https://media.tenor.com:9443/x",
        ] {
            assert!(!remote_allowed(&reqwest::Url::parse(url).unwrap()));
        }
        assert!(remote_allowed(
            &reqwest::Url::parse("https://media.tenor.com/file.gif").unwrap()
        ));
    }
}
