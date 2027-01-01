//! Remote pictures (avatars, server icons, attachments, emoji): one pipeline for all of them.
//!
//! * The CDN is asked for the display size only (`imageOptimizer.ts`: `width` / `height` / `aspect_ratio`
//!   in the fixed `SIZE_STEPS`, so every size is a variant the CDN has cached).
//! * A pool of worker threads downloads and decodes (newest request first, so what is on screen now
//!   wins over what was scrolled past) over one shared, keep-alive HTTP client.
//! * Downloaded bytes are kept on disk, so the next start shows pictures at once.
//! * Finished pictures reach the views in batches, one repaint per tick instead of one per picture.
//! * Lists play avatars on hover; profile surfaces and message media play while mounted. GIF,
//!   animated WebP and APNG are decoded from original bytes, not flattened CDN resize variants.
//!   Playback starts with a short buffer. Decoded frames are bounded and replenished only while
//!   visible; compressed originals stay on disk for looping without retaining every frame.
use gpui::{App, Global, RenderImage};
pub(crate) mod animation;
mod disk;
mod decode_budget;
mod progressive;
mod buffer;
mod stream;
pub(crate) use stream::{local_motion, local_still};
mod geometry;
pub(crate) use geometry::aspect_rect;
use geometry::{bgra, fitted};

/// CDN resize variants may flatten animated WebP/APNG. Decode the original bytes instead.
fn animation_url(url: &str) -> String {
    let Ok(mut parsed) = reqwest::Url::parse(url) else {
        return url.to_owned();
    };
    parsed.set_fragment(None);
    if parsed
        .host_str()
        .is_some_and(|host| host == "cdn.jubbio.com" || host.ends_with(".b-cdn.net") || host.ends_with(".bunny.net"))
    {
        let pairs: Vec<_> = parsed
            .query_pairs()
            .filter(|(key, _)| {
                !matches!(
                    key.as_ref(),
                    "width" | "height" | "aspect_ratio" | "format" | "auto_optimize"
                )
            })
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        parsed.set_query(None);
        if !pairs.is_empty() {
            parsed.query_pairs_mut().extend_pairs(pairs);
        }
    }
    parsed.to_string()
}
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

const WORKERS: usize = 12;
/// Device pixel ratio the pictures are sharp for.
const PIXEL_RATIO: u32 = 2;
// Compressed originals live on disk. Allow a short scroll-back window, but
// never evict the visible set just because several large images arrived at once.
const STILL_CACHE_BYTES: usize = 6 * 1024 * 1024;
const STILL_CACHE_ENTRIES: usize = 1024;
const RECLAIM_AFTER: Duration = Duration::from_millis(650);
const RECLAIM_LARGE_AFTER: Duration = Duration::from_millis(160);
/// `SIZE_STEPS` of `imageOptimizer.ts`.
const SIZE_STEPS: [u32; 22] = [
    16, 24, 32, 40, 48, 64, 80, 96, 128, 160, 192, 256, 320, 384, 512, 640, 768, 1024, 1280, 1600, 1920, 2560,
];

fn step_up(pixels: u32) -> u32 {
    SIZE_STEPS
        .iter()
        .copied()
        .find(|step| *step >= pixels)
        .unwrap_or(SIZE_STEPS[SIZE_STEPS.len() - 1])
}

/// A GIF by its address (the path, not the query).
pub fn is_gif(url: &str) -> bool {
    url.split(['?', '#'])
        .next()
        .is_some_and(|path| path.to_lowercase().ends_with(".gif"))
}

fn resizable(url: &str) -> bool {
    // `#anim` marks a picture known to move (`get_fit_animated`): the CDN would flatten it to one frame.
    if url.ends_with("#anim") {
        return false;
    }
    let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else {
        return false;
    };
    let (location, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = location.split_once('/').unwrap_or((location, ""));
    let path = path.to_lowercase();
    (host == "cdn.jubbio.com" || host.ends_with(".b-cdn.net") || host.ends_with(".bunny.net"))
        && !path.ends_with(".gif")
        && !path.ends_with(".svg")
        && !query
            .split('&')
            .any(|pair| pair.starts_with("width=") || pair.starts_with("height="))
}

/// `optimizeSquare` (`crop`: the box is filled and cropped) / `optimizeFit` (fitted, ratio kept).
/// `side` is the logical size; the CDN gets it times the pixel ratio, rounded up to a step.
pub fn optimized_url(url: &str, side: u32, crop: bool) -> String {
    // Google profile pictures carry their size as `=s96-c`.
    if url.starts_with("https://lh3.googleusercontent.com/") {
        if let Some((head, tail)) = url.rsplit_once("=s") {
            let digits = tail.chars().take_while(char::is_ascii_digit).count();
            if digits > 0 {
                return format!("{head}=s{}{}", step_up(side.max(1) * PIXEL_RATIO), &tail[digits..]);
            }
        }
    }
    if !resizable(url) {
        return url.to_owned();
    }
    let pixels = step_up(side.max(1) * PIXEL_RATIO);
    let separator = if url.contains('?') { '&' } else { '?' };
    let ratio = if crop {
        format!("&aspect_ratio={pixels}:{pixels}")
    } else {
        String::new()
    };
    format!("{url}{separator}width={pixels}&height={pixels}{ratio}")
}

// ---------------------------------------------------------------------------------------------
// Workers
// ---------------------------------------------------------------------------------------------

struct Job {
    key: String,
    url: String,
    max_side: u32,
    animated: bool,
    /// Cut to the central square: the view fills a square box (avatars, icons) and rounds it, which
    /// only works when the picture is square itself; a wide GIF would keep square corners.
    aspect: Option<(u32, u32)>,
}

struct Done {
    // Keep the reservation until the UI consumes the result, including
    // while a worker is waiting to hand a large image to the bounded queue.
    _reservation: Option<decode_budget::Reservation>,
    key: String,
    image: Option<Arc<RenderImage>>,
    animated: bool,
    retryable: bool,
    stream: Option<Arc<stream::Player>>,
}

struct Pool {
    jobs: Mutex<Vec<Job>>,
    wake: Condvar,
    done: (async_channel::Sender<Done>, async_channel::Receiver<Done>),
    client: reqwest::blocking::Client,
    directory: Option<PathBuf>,
    downloads: progressive::Downloads,
}

fn pool() -> &'static Arc<Pool> {
    static POOL: OnceLock<Arc<Pool>> = OnceLock::new();
    POOL.get_or_init(|| {
        let directory = std::env::var_os("JUBBIO_IMAGE_CACHE")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                crate::platform::cache_dir()
                    .unwrap_or_else(std::env::temp_dir)
                    .join("image-cache")
            });
        let directory = std::fs::create_dir_all(&directory).ok().map(|_| directory);
        disk::startup(directory.clone(), crate::platform::cache_dir(), env!("CARGO_PKG_VERSION"));
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(5))
            .pool_max_idle_per_host(WORKERS)
            .tcp_nodelay(true)
            .default_headers({
                // Bunny answers with WebP when the client accepts it (smaller than JPEG / PNG), like the browser.
                let mut headers = reqwest::header::HeaderMap::new();
                headers.insert(
                    reqwest::header::ACCEPT,
                    reqwest::header::HeaderValue::from_static("image/webp,image/*;q=0.8"),
                );
                headers
            })
            .build()
            .expect("http client");
        let pool = Arc::new(Pool {
            jobs: Mutex::new(Vec::new()),
            wake: Condvar::new(),
            done: async_channel::bounded(WORKERS),
            client,
            directory,
            downloads: Default::default(),
        });
        for _ in 0..WORKERS {
            let pool = pool.clone();
            std::thread::spawn(move || worker(pool));
        }
        pool
    })
}

fn worker(pool: Arc<Pool>) {
    loop {
        let job = {
            let mut jobs = pool.jobs.lock().unwrap();
            loop {
                // newest first: what was requested last is what is on screen now
                if let Some(job) = jobs.pop() {
                    break job;
                }
                jobs = pool.wake.wait(jobs).unwrap();
            }
        };
        if job.animated { stream::start(pool.clone(), job); continue; }
        let mut reservation = None;
        let mut done = finish_still_job(&job, || load_still(&pool, &job.url, job.max_side, job.aspect, &mut reservation));
        done._reservation = reservation;
        let _ = pool.done.0.send_blocking(done);
    }
}

fn finish_still_job(job: &Job, decode: impl FnOnce() -> Option<image::Frame>) -> Done {
    let frame = std::panic::catch_unwind(std::panic::AssertUnwindSafe(decode)).unwrap_or_else(|_| {
        crate::diagnostics::record("Image decoder panicked");
        None
    });
    Done {
        _reservation: None,
        key: job.key.clone(),
        retryable: frame.is_none(),
        image: frame.map(|frame| Arc::new(RenderImage::new([frame]))),
        animated: false,
        stream: None,
    }
}

fn cache_file(pool: &Pool, url: &str) -> Option<PathBuf> {
    let digest = Sha256::digest(url.as_bytes());
    let name: String = digest.iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    pool.directory.as_ref().map(|directory| directory.join(name))
}

// Sticker audio uses the same bounded, age-swept disk cache as media. Prefixing
// the key keeps audio out of image decoders. Called only on explicit playback.
pub(crate) fn sticker_audio_bytes(url: &str, fetch: impl FnOnce() -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let file = cache_file(pool(), &format!("sticker-audio:{url}"));
    if let Some(path) = &file {
        if let Ok(bytes) = std::fs::read(path) {
            if valid_sticker_clip(&bytes) {
                disk::touch(path);
                return Some(bytes);
            }
            let _ = std::fs::remove_file(path);
        }
    }
    let bytes = fetch()?;
    if !valid_sticker_clip(&bytes) { return None; }
    if let Some(path) = file {
        if let Some(dir) = path.parent() {
            let part = dir.join(format!("jubbio-image-{}-{:016x}.part", std::process::id(), rand::random::<u64>()));
            if std::fs::write(&part, &bytes).and_then(|_| std::fs::rename(&part, &path)).is_ok() {
                disk::stored(dir, bytes.len() as u64);
            } else {
                let _ = std::fs::remove_file(part);
            }
        }
    }
    Some(bytes)
}

fn valid_sticker_clip(bytes: &[u8]) -> bool {
    (45..=240044).contains(&bytes.len()) && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE"
        && u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize == bytes.len() - 8
}

/// The most a picture (or an SVG) fetched from the network may be.
const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
/// The most an SVG document may be (a vector badge is a few kilobytes).
const MAX_SVG_BYTES: usize = 2 * 1024 * 1024;

/// SVG options for content that comes from the network: no file of this computer is read through an
/// `<image href="C:\\...">` reference (the default resolver opens any path that exists), only
/// `data:` images inside the document are drawn.
fn svg_options() -> resvg::usvg::Options<'static> {
    let mut options = resvg::usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    options
}

/// Rasterize SVG bytes to an RGBA image that fits `max_side` (ratio kept). Used for CDN assets the
/// raster `image` crate cannot decode — badge icons are served as `.svg`.
pub(crate) fn rasterize_svg(bytes: &[u8], max_side: u32) -> Option<image::RgbaImage> {
    use resvg::tiny_skia;
    use resvg::usvg;
    if bytes.len() > MAX_SVG_BYTES {
        return None;
    }
    let tree = usvg::Tree::from_data(bytes, &svg_options()).ok()?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let (tw, th) = fitted(w.ceil() as u32, h.ceil() as u32, max_side);
    let scale = (tw as f32 / w).min(th as f32 / h);
    let mut pixmap = tiny_skia::Pixmap::new(tw.max(1), th.max(1))?;
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    image::RgbaImage::from_raw(pixmap.width(), pixmap.height(), pixmap.take())
}

/// The first frame, decoded and fitted.
fn load_still(
    pool: &Pool, url: &str, max_side: u32, aspect: Option<(u32, u32)>,
    reservation: &mut Option<decode_budget::Reservation>,
) -> Option<image::Frame> {
    use image::ImageDecoder;
    let Ok(download) = pool.downloads.get(pool, url) else {
        trace_failure("download", url);
        return None;
    };
    // SeekFrom::End waits for the progressive download to finish, including
    // any transfer error. Decode directly from disk without a second copy.
    let mut reader = download.reader();
    let len = reader.seek(SeekFrom::End(0)).ok()?;
    if len > MAX_IMAGE_BYTES { return None; }
    reader.rewind().ok()?;
    let raster = image::ImageReader::new(BufReader::new(reader)).with_guessed_format().ok()?;
    let decoded = raster.into_decoder().and_then(|mut decoder| {
        // Match ImageReader::decode's allocation limits before allocating
        // pixels. Charge both the source and the fitted BGRA output.
        let mut limits = image::Limits::default();
        let bytes = decoder.total_bytes();
        limits.reserve(bytes)?;
        decoder.set_limits(limits)?;
        let (w, h) = decoder.dimensions();
        let (w, h) = fitted(w, h, max_side);
        *reservation = decode_budget::reserve(bytes.saturating_add(u64::from(w) * u64::from(h) * 4));
        image::DynamicImage::from_decoder(decoder)
    }).ok().or_else(|| {
        if len > MAX_SVG_BYTES as u64 { return None; }
        let mut bytes = Vec::with_capacity(len as usize);
        download.reader().read_to_end(&mut bytes).ok()?;
        rasterize_svg(&bytes, max_side).map(image::DynamicImage::ImageRgba8)
    });
    let Some(decoded) = decoded else {
        pool.downloads.invalidate(pool, url, &download);
        trace_failure("decode", url);
        return None;
    };
    let decoded = match aspect.map(|ratio| aspect_rect(decoded.width(), decoded.height(), ratio)) {
        Some((x, y, w, h)) if (w, h) != (decoded.width(), decoded.height()) => decoded.crop_imm(x, y, w, h),
        _ => decoded,
    };
    let decoded = if decoded.width() > max_side || decoded.height() > max_side {
        decoded.thumbnail(max_side, max_side)
    } else {
        decoded
    };
    Some(image::Frame::new(bgra(decoded.into_rgba8())))
}

// ---------------------------------------------------------------------------------------------
// The views' side
// ---------------------------------------------------------------------------------------------

/// Pictures by requested address (plus `#animated`). Global, so every view and component shares it.
#[derive(Default)]
struct Store {
    responsive_covers: HashMap<String, ResponsiveCover>,
    responsive_wake: bool,
    streams: HashMap<String, Arc<stream::Player>>,
    cache: HashMap<String, Option<Arc<RenderImage>>>,
    still_entries: HashMap<String, StillEntry>,
    still_bytes: usize,
    queued: HashSet<String>,
    frame_start: Option<Instant>,
    reclaiming: bool,
    animation_used: HashMap<String, std::time::Instant>,
    failed_at: HashMap<String, std::time::Instant>,
    pumping: bool,
}

struct ResponsiveCover {
    width: u32,
    desired: u32,
    changed: std::time::Instant,
    image: Weak<RenderImage>,
}

struct StillEntry {
    bytes: usize,
    used: Instant,
}

impl Global for Store {}

pub(crate) fn bench_stats(cx: &App) {
    if let Some(store) = cx.try_global::<Store>() {
        let buffered: usize = store.streams.values().map(|stream| stream.buffered_bytes()).sum();
        let posters: usize = store.animation_used.keys().filter_map(|key| {
            store.cache.get(key)?.as_ref()?.as_bytes(0).map(<[u8]>::len)
        }).sum();
        let advanced = store.streams.iter().filter(|(key, player)| {
            store.cache.get(*key).and_then(Option::as_ref).is_some_and(|poster| !player.holds_poster(poster))
        }).count();
        eprintln!("bench-media still={} posters={} buffered={} streams={} queued={} misses={} advanced={advanced}",
            store.still_bytes, posters, buffered, store.streams.len(), store.queued.len(), store.failed_at.len());
    }
}

/// Populate native layout fixtures without image downloads or animation workers.
#[cfg(test)]
pub(crate) fn seed_test_image(url: &str, dimensions: Option<(u32, u32)>, cx: &mut App) {
    let image = dimensions.map(|(w, h)| Arc::new(RenderImage::new(vec![image::Frame::new(image::RgbaImage::new(w, h))])));
    let store = cx.default_global::<Store>();
    for side in [14, 20, 64, 128, 400, 768] {
        for crop in [false, true] {
            for animated in [false, true] {
                store.cache.insert(key_of(url, side, crop, animated), image.clone());
            }
        }
    }
}

/// Exercise the native GIF decoder and image playback without a CDN connection.
#[cfg(all(test, windows, debug_assertions))]
pub(crate) fn bench_voice_gif(cx: &mut App) {
    let url = "https://fixture.invalid/gpui-voice.gif";
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("vendor/gpui/examples/image/black-cat-typing.gif");
    let bytes = std::fs::read(source).expect("gallery animation fixture");
    let frames = animation::decode(&bytes, 160, Some((1, 1))).expect("decode gallery GIF");
    assert!(frames.len() > 1);
    let still = Arc::new(RenderImage::new(vec![frames[0].clone()]));
    let animation = Arc::new(RenderImage::new(frames));
    let store = cx.default_global::<Store>();
    for side in SIZE_STEPS {
        let side = side / PIXEL_RATIO;
        store.cache.insert(key_of(url, side, true, false), Some(still.clone()));
        store.cache.insert(key_of(url, side, true, true), Some(animation.clone()));
    }
}

/// A fixture with no still fallback, for testing consumers of the original animation.
#[cfg(test)]
pub(crate) fn seed_test_animation(url: &str, cx: &mut App) {
    seed_test_image(url, None, cx);
    let frames = [20, 80].map(|ms| image::Frame::from_parts(
        image::RgbaImage::new(32, 32), 0, 0, image::Delay::from_numer_denom_ms(ms, 1),
    ));
    let animation = Arc::new(RenderImage::new(Vec::from(frames)));
    cx.default_global::<Store>().cache.insert(key_of(url, 32, false, true), Some(animation));
}

impl Store {
    fn cached(&mut self, key: &str) -> Option<Option<Arc<RenderImage>>> {
        if self
            .failed_at
            .get(key)
            .is_some_and(|at| at.elapsed() >= Duration::from_secs(5))
        {
            self.remove_still(key);
            return None;
        }
        let entry = self.cache.get(key)?.clone();
        if let Some(still) = self.still_entries.get_mut(key) {
            still.used = Instant::now();
        }
        if entry.as_ref().is_some_and(|image| image.frame_count() > 1 || image.stream().is_some()) {
            if let Some(used) = self.animation_used.get_mut(key) {
                *used = Instant::now();
            }
        }
        Some(entry)
    }

    fn remove_still(&mut self, key: &str) -> Option<Arc<RenderImage>> {
        if let Some(entry) = self.still_entries.remove(key) {
            self.still_bytes -= entry.bytes;
        }
        self.failed_at.remove(key);
        self.cache.remove(key).flatten()
    }

    fn over_budget(&self) -> bool {
        self.still_bytes > STILL_CACHE_BYTES || self.still_entries.len() > STILL_CACHE_ENTRIES
    }

    fn trim_stills(&mut self) -> Vec<Arc<RenderImage>> {
        if !self.over_budget() {
            return Vec::new();
        }
        let mut candidates: Vec<_> = self.still_entries.iter()
            .filter(|(_, still)| self.frame_start.is_none_or(|start| still.used < start))
            .filter(|(key, _)| self.cache.get(*key).and_then(Option::as_ref)
                .is_none_or(|image| Arc::strong_count(image) == 1))
            .map(|(key, still)| (still.used, key.clone()))
            .collect();
        candidates.sort_unstable_by_key(|(used, _)| *used);
        let mut evicted = Vec::new();
        for (_, key) in candidates {
            if !self.over_budget() {
                break;
            }
            evicted.extend(self.remove_still(&key));
        }
        self.responsive_covers.retain(|_, cover| {
            cover.image.strong_count() != 0 || cover.changed.elapsed() < Duration::from_secs(1)
        });
        evicted
    }
    fn trim_animations(&mut self) -> Vec<Arc<RenderImage>> {
        let idle: Vec<_> = self.animation_used.iter()
            .filter(|(key, used)| {
                let Some(image) = self.cache.get(*key).and_then(Option::as_ref) else { return true };
                let large = image.as_bytes(0).is_some_and(|bytes| bytes.len() >= 256 * 1024);
                let grace = if large { RECLAIM_LARGE_AFTER } else { RECLAIM_AFTER };
                if used.elapsed() < grace { return false; }
                // One cache reference plus, before playback starts, the
                // buffer's reference to the very same first frame.
                let held = Arc::strong_count(image);
                held == 1 || (held == 2 && self.streams.get(*key).is_some_and(|p| p.holds_poster(image)))
            })
            .map(|(key, _)| key.clone())
            .collect();
        let mut evicted = Vec::new();
        for key in idle {
            self.animation_used.remove(&key);
            self.streams.remove(&key);
            evicted.extend(self.cache.remove(&key).flatten());
        }
        evicted
    }
}

// GPUI may release the last element after the download queue drains. Check
// again after the hover/scroll grace period, even when the next screen makes
// no requests. Reclaiming unused entries must not invalidate the window.
pub(crate) fn begin_frame(cx: &mut App) {
    if !cx.has_global::<Store>() { return; }
    cx.global_mut::<Store>().frame_start = Some(Instant::now());
    schedule_reclaim(cx);
}

fn schedule_reclaim(cx: &mut App) {
    let store = cx.global_mut::<Store>();
    if store.reclaiming || (!store.over_budget() && store.animation_used.is_empty()) { return; }
    store.reclaiming = true;
    cx.spawn(async move |cx| {
        cx.background_executor().timer(RECLAIM_LARGE_AFTER).await;
        let _ = cx.update(|cx| {
            let store = cx.global_mut::<Store>();
            store.reclaiming = false;
            let mut evicted = store.trim_stills();
            evicted.extend(store.trim_animations());
            // A mounted image will be checked again on the next UI frame.
            // Sleeping players don't need a periodic wake indefinitely.
            let animations = store.animation_used.values().any(|at| at.elapsed() < RECLAIM_AFTER);
            for image in evicted {
                cx.drop_image(image, None);
            }
            if animations { schedule_reclaim(cx); }
        });
    }).detach();
}

/// The handle views keep as `self.images`; the pictures themselves live in the global `Store`.
#[derive(Default)]
pub struct Images;

impl Images {
    /// Keep the previous cover visible during resize and only recrop after the width settles.
    pub fn get_responsive_cover(&mut self, url: &str, width: u32, height: u32, cx: &mut App) -> Option<Arc<RenderImage>> {
        let key = format!("{url}#responsive-{height}");
        let (width, fallback, waiting) = {
            let store = cx.default_global::<Store>();
            let cover = store.responsive_covers.entry(key.clone()).or_insert_with(|| ResponsiveCover {
                width, desired: width, changed: Instant::now(), image: Weak::new(),
            });
            if cover.desired != width { cover.desired = width; cover.changed = std::time::Instant::now(); }
            let waiting = cover.width != cover.desired && cover.changed.elapsed() < Duration::from_millis(140);
            if !waiting { cover.width = cover.desired; }
            (cover.width, cover.image.upgrade(), waiting)
        };
        if waiting && !cx.default_global::<Store>().responsive_wake {
            cx.default_global::<Store>().responsive_wake = true;
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_millis(140)).await;
                let _ = cx.update(|cx| {
                    cx.default_global::<Store>().responsive_wake = false;
                    cx.refresh_windows();
                });
            }).detach();
        }
        if let Some(image) = request_cover(url, width, height, false, cx) {
            cx.default_global::<Store>().responsive_covers.get_mut(&key).unwrap().image = Arc::downgrade(&image);
            Some(image)
        } else { fallback }
    }
    /// The picture (first frame of an animated one) when it is ready; otherwise queues it.
    pub fn get(&mut self, url: &str, side: u32, cx: &mut App) -> Option<Arc<RenderImage>> {
        request(url, side, true, false, cx)
    }

    /// A picture cropped to the central `width`:`height` part (banners), so a view that fills a box of
    /// that ratio and rounds a corner really shows the rounded corner.
    pub fn get_cover(&mut self, url: &str, width: u32, height: u32, cx: &mut App) -> Option<Arc<RenderImage>> {
        request_cover(url, width, height, false, cx)
    }

    /// Preserve animation while cover-cropping every frame to the banner's rounded paint bounds.
    pub fn get_cover_playing(
        &mut self,
        url: &str,
        width: u32,
        height: u32,
        playing: bool,
        cx: &mut App,
    ) -> Option<Arc<RenderImage>> {
        if playing {
            if let Some(image) = request_cover(url, width, height, true, cx) {
                return Some(image);
            }
            if is_gif(url) {
                let store = cx.default_global::<Store>();
                if store.queued.contains(&format!("{}#b{width}x{height}a", animation_url(url))) {
                    return store.cached(&format!("{}#b{width}x{height}s", optimized_url(url, width, false))).flatten();
                }
            }
        }
        request_cover(url, width, height, false, cx)
    }

    /// A picture shown whole (attachments): the CDN fits it into `side` instead of cropping a square.
    pub fn get_fit(&mut self, url: &str, side: u32, cx: &mut App) -> Option<Arc<RenderImage>> {
        request(url, side, false, false, cx)
    }

    /// Like `get`, but while `playing` an animated picture uses a bounded progressive buffer (a still is
    /// returned until the first frame is ready). Cropped to a square like an avatar.
    pub fn get_playing(&mut self, url: &str, side: u32, playing: bool, cx: &mut App) -> Option<Arc<RenderImage>> {
        playing_or_still(url, side, true, playing, cx)
    }

    /// A whole picture that is known to move (its content type says GIF / animated WebP) though its
    /// address does not end in `.gif`: requested as it is, with progressive frame decoding.
    pub fn get_fit_animated(&mut self, url: &str, side: u32, cx: &mut App) -> Option<Arc<RenderImage>> {
        if url.is_empty() {
            return None;
        }
        playing_or_still(url, side, false, true, cx)
    }

    /// `get_playing` for pictures shown whole.
    pub fn get_fit_playing(&mut self, url: &str, side: u32, playing: bool, cx: &mut App) -> Option<Arc<RenderImage>> {
        playing_or_still(url, side, false, playing, cx)
    }
}

fn playing_or_still(url: &str, side: u32, crop: bool, playing: bool, cx: &mut App) -> Option<Arc<RenderImage>> {
    if playing {
        if let Some(animation) = request(url, side, crop, true, cx) {
            return Some(animation);
        }
        // GIF already delivers a poster as soon as the first frame is decoded.
        // Reuse a cached still on hover. On failure the next repaint requests
        // the normal static fallback, including for mislabelled files.
        if is_gif(url) {
            let store = cx.default_global::<Store>();
            if store.queued.contains(&key_of(url, side, crop, true)) {
                return store.cached(&key_of(url, side, crop, false)).flatten();
            }
        }
    }
    request(url, side, crop, false, cx)
}

fn key_of(url: &str, side: u32, crop: bool, animated: bool) -> String {
    let requested = if animated {
        animation_url(url)
    } else {
        optimized_url(url, side, crop)
    };
    format!(
        "{requested}#{}{}",
        if crop { "c" } else { "f" },
        if animated { "a" } else { "s" }
    )
}

/// `Some(entry)` when the picture was requested before (`entry` is `None` while failed).
fn request_cover(url: &str, width: u32, height: u32, animated: bool, cx: &mut App) -> Option<Arc<RenderImage>> {
    if url.is_empty() {
        return None;
    }
    let requested = if animated {
        animation_url(url)
    } else {
        optimized_url(url, width, false)
    };
    let key = format!("{requested}#b{width}x{height}{}", if animated { "a" } else { "s" });
    let store = cx.default_global::<Store>();
    if let Some(entry) = store.cached(&key) {
        return entry;
    }
    if !store.queued.insert(key.clone()) {
        return None;
    }
    let pool = pool();
    let job = Job {
        key,
        url: requested,
        max_side: step_up(width.max(1) * PIXEL_RATIO),
        animated,
        aspect: Some((width, height)),
    };
    pool.jobs.lock().unwrap().push(job);
    pool.wake.notify_one();
    start_pump(cx);
    None
}

fn request(url: &str, side: u32, crop: bool, animated: bool, cx: &mut App) -> Option<Arc<RenderImage>> {
    if let Some(name) = url.strip_prefix(crate::chat::character_emoji::PREFIX) {
        return crate::chat::character_emoji::Drawings::for_app(cx).get(name);
    }
    if url.is_empty() {
        return None;
    }
    let key = key_of(url, side, crop, animated);
    let store = cx.default_global::<Store>();
    if let Some(entry) = store.cached(&key) {
        return entry;
    }
    if !store.queued.insert(key.clone()) {
        return None;
    }
    let pool = pool();
    let job = Job {
        key,
        url: if animated {
            animation_url(url)
        } else {
            optimized_url(url, side, crop)
        },
        max_side: step_up(side.max(1) * PIXEL_RATIO),
        animated,
        aspect: crop.then_some((1, 1)),
    };
    pool.jobs.lock().unwrap().push(job);
    pool.wake.notify_one();
    start_pump(cx);
    None
}

/// Sleep until the first result. Batch the rest for a single repaint without
/// polling slow downloads, or letting a burst queue unlimited decoded frames.
fn start_pump(cx: &mut App) {
    let store = cx.default_global::<Store>();
    if store.pumping {
        return;
    }
    store.pumping = true;
    store.frame_start.get_or_insert_with(Instant::now);
    cx.spawn(async move |cx| loop {
        let receiver = &pool().done.1;
        let Ok(first) = receiver.recv().await else { break };
        if receiver.len() < WORKERS {
            cx.background_executor().timer(Duration::from_millis(12)).await;
        }
        let mut finished = vec![first];
        while finished.len() <= WORKERS {
            let Ok(done) = receiver.try_recv() else { break };
            finished.push(done);
        }
        let keep_going = cx
            .update(|cx| {
                let arrived = finished.iter().any(|done| done.image.is_some()
                    || (done.animated && is_gif(&done.key)));
                trace(finished.len());
                let store = cx.default_global::<Store>();
                for done in finished {
                    store.queued.remove(&done.key);
                    if done.retryable {
                        store.failed_at.insert(done.key.clone(), std::time::Instant::now());
                    } else {
                        store.failed_at.remove(&done.key);
                    }
                    let image = done.image;
                    if done.animated && image.as_ref().is_some_and(|image| image.frame_count() > 1 || image.stream().is_some()) {
                        store.animation_used.insert(done.key.clone(), std::time::Instant::now());
                    }
                    if let Some(player) = done.stream { store.streams.insert(done.key.clone(), player); }
                    if !done.animated || image.is_none() {
                        let bytes = image.as_ref().map_or(0, |image| {
                            (0..image.frame_count()).filter_map(|frame| image.as_bytes(frame))
                                .map(<[u8]>::len).sum()
                        });
                        store.still_bytes += bytes;
                        store.still_entries.insert(done.key.clone(), StillEntry { bytes, used: Instant::now() });
                    }
                    store.cache.insert(done.key, image);
                }
                let mut evicted = store.trim_stills();
                // Fast scrolling can introduce many decoders between timer
                // ticks. Reclaim unmounted players during an existing batch.
                if store.streams.len() > 4 {
                    evicted.extend(store.trim_animations());
                }
                let idle = store.queued.is_empty();
                if idle {
                    store.pumping = false;
                }
                for image in evicted {
                    cx.drop_image(image, None);
                }
                schedule_reclaim(cx);
                if arrived {
                    cx.refresh_windows();
                }
                !idle
            })
            .unwrap_or(false);
        if !keep_going {
            break;
        }
    })
    .detach();
}

/// `JUBBIO_TRACE_IMAGES=1` prints when pictures arrive (milliseconds since the first one).
fn trace(count: usize) {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    let start = START.get_or_init(std::time::Instant::now);
    if std::env::var_os("JUBBIO_TRACE_IMAGES").is_some() {
        eprintln!("images: +{count} at {} ms", start.elapsed().as_millis());
    }
}

/// An `img` for a picture that may move. The element id carries the frame count: the element keeps
/// the index of the frame it is on, and reusing one id for a still and its animation (hover on / off)
/// would leave that index past the end of the single-frame picture.
pub fn picture(image: Arc<RenderImage>, key: impl std::fmt::Display) -> gpui::Stateful<gpui::Img> {
    use gpui::InteractiveElement as _;
    let frames = image.frame_count();
    gpui::img(image).id(gpui::ElementId::Name(format!("{key}#{frames}").into()))
}

fn trace_failure(stage: &str, url: &str) {
    if std::env::var_os("JUBBIO_TRACE_IMAGES").is_some() {
        eprintln!("image FAILED ({stage}): {url}");
    }
}

#[cfg(test)]
mod still_cache_tests {
    use super::*;

    #[gpui::test]
    fn tag_preview_plays_avatar_and_banner_without_hover(cx: &mut gpui::TestAppContext) {
        use crate::{guild_preview::TagAccess, home::HomeView, rest::types::discovery::DiscoveryGuild};
        use gpui::AppContext;

        cx.update(|cx| {
            jubbio_ui::init(cx);
            let home = cx.new(|cx| HomeView::create(cx, false));
            home.update(cx, |home, cx| {
                let avatar = "avatar.gif";
                let banner = "banner.gif";
                let avatar_key = key_of(avatar, 80, true, true);
                let banner_key = format!("{banner}#b448x160a");
                seed_test_animation(avatar, cx);
                let store = cx.default_global::<Store>();
                let frames = store.cache[&key_of(avatar, 32, false, true)].clone();
                let before = Instant::now() - Duration::from_secs(1);
                for key in [&avatar_key, &banner_key] {
                    store.cache.insert(key.clone(), frames.clone());
                    store.animation_used.insert(key.clone(), before);
                }
                store.cache.insert(format!("{banner}#b448x160s"), None);
                home.open_guild_preview(DiscoveryGuild {
                    id: "99".into(),
                    avatar_url: Some(avatar.into()),
                    banner_url: Some(banner.into()),
                    ..Default::default()
                }, cx);
                home.guild_preview.as_mut().unwrap().tag_access = Some(TagAccess::Member);
                home.guild_preview_layer(cx).unwrap();
                let store = cx.default_global::<Store>();
                assert!(store.animation_used[&avatar_key] > before);
                assert!(store.animation_used[&banner_key] > before);

                // A still-visible tag must re-fetch its resolved URLs after losing the animated banner.
                let drop = serde_json::json!({"guild_id":"99","old_tier":3,"new_tier":2});
                home.server_tag_event("guild_boost_tier_change", &drop, cx);
                assert_eq!(home.tag_preview_request.as_ref().map(|(_, id)| id.as_str()), Some("99"));
                home.close_guild_preview(cx);
                assert!(home.tag_preview_request.is_none());
            });
        });
    }

    #[gpui::test]
    fn cached_pane_pins_only_its_visible_stills(cx: &mut gpui::TestAppContext) {
        use gpui::{prelude::*, AnyView, Context, Entity, StyleRefinement, Window, div, img, px};
        use std::cell::Cell;
        use std::rc::Rc;

        struct Rail(Weak<RenderImage>, Rc<Cell<usize>>);
        impl Render for Rail {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                self.1.set(self.1.get() + 1);
                img(self.0.upgrade().unwrap()).size(px(32.))
            }
        }
        struct Root(Option<Entity<Rail>>);
        impl Render for Root {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().children(self.0.as_ref().map(|rail| {
                    AnyView::from(rail.clone()).cached(StyleRefinement::default().size_full())
                }))
            }
        }

        let image = Arc::new(RenderImage::new([image::Frame::new(image::RgbaImage::new(32, 32))]));
        let weak = Arc::downgrade(&image);
        let renders = Rc::new(Cell::new(0));
        let mut store = Store::default();
        store.cache.insert("icon".into(), Some(image));
        store.still_bytes = STILL_CACHE_BYTES + 1;
        store.still_entries.insert("icon".into(), StillEntry { bytes: store.still_bytes, used: Instant::now() });
        let (root, cx) = cx.add_window_view(|_, cx| Root(Some(cx.new(|_| Rail(weak.clone(), renders.clone())))));
        cx.update(|window, cx| window.draw(cx).clear());
        let initial = renders.get();
        assert!(initial > 0);
        for _ in 0..4 {
            root.update(cx, |_, cx| cx.notify());
            cx.update(|window, cx| window.draw(cx).clear());
            assert!(store.trim_stills().is_empty(), "evicted an icon still used by the replayed scene");
        }
        assert_eq!(renders.get(), initial, "expected replay without a fresh image request");
        root.update(cx, |root, cx| { root.0 = None; cx.notify(); });
        for _ in 0..2 { cx.update(|window, cx| window.draw(cx).clear()); }
        assert_eq!(store.trim_stills().len(), 1);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn decoder_panic_completes_the_job_and_the_next_one_can_run() {
        let job = Job {
            key: "image".into(), url: String::new(), max_side: 16, animated: false, aspect: None,
        };
        let done = finish_still_job(&job, || panic!("synthetic decoder panic"));
        assert_eq!(done.key, job.key);
        assert!(done.retryable);
        assert!(done.image.is_none());
        let done = finish_still_job(&job, || Some(image::Frame::new(image::RgbaImage::new(1, 1))));
        assert!(!done.retryable);
        assert_eq!(done.image.unwrap().frame_count(), 1);
    }

    #[test]
    fn a_corrupt_disk_entry_is_replaced_on_the_next_image_request() {
        use std::net::TcpListener;
        let dir = std::env::temp_dir().join(format!("jubbio-image-cache-{:032x}", rand::random::<u128>()));
        std::fs::create_dir_all(&dir).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/image", listener.local_addr().unwrap());
        let pool = Pool {
            jobs: Default::default(), wake: Condvar::new(), done: async_channel::bounded(WORKERS),
            client: reqwest::blocking::Client::builder().no_proxy().timeout(Duration::from_secs(2)).build().unwrap(),
            directory: Some(dir.clone()), downloads: Default::default(),
        };
        let file = cache_file(&pool, &url).unwrap();
        std::fs::write(&file, b"not an image").unwrap();
        assert!(load_still(&pool, &url, 16, None, &mut None).is_none());
        assert!(!file.exists());

        let server = std::thread::spawn(move || {
            use std::io::Write;
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::DynamicImage::new_rgba8(1, 1).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
            let body = bytes.into_inner();
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut request = [0; 1024];
            let _ = socket.read(&mut request);
            write!(socket, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
            socket.write_all(&body).unwrap();
        });
        assert!(load_still(&pool, &url, 16, None, &mut None).is_some());
        server.join().unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn oversized_current_frame_survives_until_the_view_moves_on() {
        let mut store = Store::default();
        let now = Instant::now();
        store.frame_start = Some(now);
        store.still_bytes = STILL_CACHE_BYTES + 1;
        let image = RenderImage::new([image::Frame::new(image::RgbaImage::new(1, 1))]);
        store.cache.insert("current".into(), Some(Arc::new(image)));
        store.still_entries.insert("current".into(), StillEntry { bytes: store.still_bytes, used: now });
        assert!(store.trim_stills().is_empty());
        store.frame_start = Some(now + Duration::from_millis(1));
        assert_eq!(store.trim_stills().len(), 1);
        assert_eq!(store.still_bytes, 0);
        assert!(store.cache.is_empty());
    }

    #[test]
    fn shared_poster_is_released_when_no_view_holds_it() {
        let mut store = Store::default();
        let (player, image) = stream::Player::new(image::Frame::new(image::RgbaImage::new(512, 512)));
        let weak_player = Arc::downgrade(&player);
        let weak_image = Arc::downgrade(&image);
        let sample = gpui::ImageStream::frame(&*player, Instant::now(), false);
        assert!(Arc::ptr_eq(&image, &sample.image));
        store.streams.insert("test".into(), player);
        store.cache.insert("test".into(), Some(image));
        store.animation_used.insert("test".into(), Instant::now() - RECLAIM_LARGE_AFTER);
        assert!(store.trim_animations().is_empty());
        drop(sample);
        assert_eq!(store.trim_animations().len(), 1);
        assert!(weak_image.upgrade().is_none() && weak_player.upgrade().is_none());
    }

    #[test]
    fn one_idle_animation_is_released_but_recent_and_mounted_images_survive() {
        let mut store = Store::default();
        let now = Instant::now();
        for (key, used) in [("idle", now - RECLAIM_AFTER), ("recent", now), ("mounted", now - RECLAIM_AFTER)] {
            let image = RenderImage::new([image::Frame::new(image::RgbaImage::new(1, 1))]);
            store.cache.insert(key.into(), Some(Arc::new(image)));
            store.animation_used.insert(key.into(), used);
        }
        let mounted = store.cache["mounted"].clone();
        assert_eq!(store.trim_animations().len(), 1);
        assert!(!store.cache.contains_key("idle"));
        assert!(store.cache.contains_key("recent"));
        assert!(store.cache.contains_key("mounted"));
        drop(mounted);
        assert_eq!(store.trim_animations().len(), 1);
        assert_eq!(store.animation_used.len(), 1);
    }

    #[test]
    fn byte_budget_evicts_oldest_idle_image_and_keeps_live_images() {
        let mut store = Store::default();
        let now = Instant::now();
        for (name, seconds_ago) in [("live", 5), ("idle-old", 3), ("idle-new", 1)] {
            let image = RenderImage::new(vec![image::Frame::new(image::RgbaImage::new(1, 1))]);
            let bytes = STILL_CACHE_BYTES / 2;
            store.cache.insert(name.to_owned(), Some(Arc::new(image)));
            store.still_entries.insert(name.to_owned(), StillEntry {
                bytes,
                used: now - Duration::from_secs(seconds_ago),
            });
            store.still_bytes += bytes;
        }
        let live = store.cache["live"].clone().unwrap();

        assert_eq!(store.trim_stills().len(), 1);
        assert_eq!(store.still_bytes, STILL_CACHE_BYTES);
        assert!(!store.cache.contains_key("idle-old"));
        assert!(store.cache.contains_key("idle-new"));
        assert!(Arc::ptr_eq(store.cache["live"].as_ref().unwrap(), &live));
    }
}

#[cfg(test)]
mod icon_probe {
    /// Run by hand: draws the mute / deafen icons of the voice UI on a dark ground into the scratchpad for a look.
    #[test]
    #[ignore]
    fn draw_voice_status_icons() {
        let names = [
            "jubbio-microphone-bold-muted-20", "solar-microphone-bold", "jubbio-headphones-bold-muted-20", "jubbio-headphone", "jubbio-headphone-off",
            "jubbio-microphone", "jubbio-microphone-off", "jubbio-microphone-bold-muted-26", "jubbio-headphones-bold-muted-18",
        ];
        let tile = 96u32;
        let mut sheet = image::RgbaImage::from_pixel(tile * names.len() as u32, tile, image::Rgba([24, 24, 28, 255]));
        for (index, name) in names.iter().enumerate() {
            let path = format!("{}/assets/icons/{name}.svg", env!("CARGO_MANIFEST_DIR"));
            let svg = std::fs::read_to_string(path).unwrap().replace("currentColor", "#f87171");
            let icon = super::rasterize_svg(svg.as_bytes(), tile).unwrap();
            image::imageops::overlay(&mut sheet, &icon, i64::from(index as u32 * tile), 0);
        }
        sheet.save(std::env::var("ICON_SHEET").unwrap_or_else(|_| "icons.png".into())).unwrap();
    }
}

/// The central `ratio` (width / height) part of a still picture as a picture of its own. `img` with
/// `ObjectFit::Cover` rounds the corners of the oversized fitted rectangle, which lies outside the box,
/// so a cover picture in a rounded box shows square corners; a picture that already has the box's ratio
/// and is drawn with `ObjectFit::Fill` rounds the corners that are really visible.
pub fn cover_crop(image: &Arc<RenderImage>, ratio: f32) -> Arc<RenderImage> {
    use std::sync::Mutex;
    static CACHE: Mutex<Vec<(usize, u32, Arc<RenderImage>)>> = Mutex::new(Vec::new());
    let key = (image.id.0, ratio.to_bits());
    if let Some(hit) = CACHE.lock().unwrap().iter().find(|(id, bits, _)| (*id, *bits) == key) {
        return hit.2.clone();
    }
    let size = image.size(0);
    let (width, height) = (size.width.0.max(1) as u32, size.height.0.max(1) as u32);
    let Some(bytes) = image.as_bytes(0) else { return image.clone() };
    if bytes.len() < (width * height * 4) as usize || image.frame_count() != 1 {
        return image.clone();
    }
    let (crop_w, crop_h) = if width as f32 / height as f32 > ratio {
        (((height as f32 * ratio).round() as u32).clamp(1, width), height)
    } else {
        (width, ((width as f32 / ratio).round() as u32).clamp(1, height))
    };
    if (crop_w, crop_h) == (width, height) {
        return image.clone();
    }
    let (x0, y0) = ((width - crop_w) / 2, (height - crop_h) / 2);
    let mut out = Vec::with_capacity((crop_w * crop_h * 4) as usize);
    for row in y0..y0 + crop_h {
        let start = ((row * width + x0) * 4) as usize;
        out.extend_from_slice(&bytes[start..start + (crop_w * 4) as usize]);
    }
    let Some(buffer) = image::RgbaImage::from_raw(crop_w, crop_h, out) else { return image.clone() };
    let cropped = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
    let mut cache = CACHE.lock().unwrap();
    if cache.len() >= 8 {
        cache.remove(0);
    }
    cache.push((key.0, key.1, cropped.clone()));
    cropped
}
