use super::{
    buffer::{Buffer, Packet},
    geometry::{aspect_rect, bgra, fitted},
    progressive, Done, Job, Pool,
};
use gpui::{ImageStream, RenderImage, StreamFrame};
use image::Frame;
use std::{
    io::{BufReader, Read, Seek, SeekFrom},
    sync::{Arc, Condvar, Mutex},
    time::Instant,
};

struct Shared {
    buffer: Mutex<Buffer<Arc<RenderImage>>>,
    changed: Condvar,
}
pub(super) struct Player {
    shared: Arc<Shared>,
}
impl Player {
    // GPUI keeps the source for layout. Share its pixels with the first
    // playback packet until the clock advances. The back edge is weak.
    pub(super) fn new(first: Frame) -> (Arc<Self>, Arc<RenderImage>) {
        let player = Arc::new_cyclic(|weak: &std::sync::Weak<Player>| {
            let frame = Packet {
                delay: gpui::image_frame_duration(first.delay()),
                bytes: first.buffer().len(),
                value: Arc::new(RenderImage::new([first]).with_stream(weak.clone())),
            };
            Self {
                shared: Arc::new(Shared {
                    buffer: Mutex::new(Buffer::new(frame)),
                    changed: Condvar::new(),
                }),
            }
        });
        let image = player.shared.buffer.lock().unwrap().current.value.clone();
        (player, image)
    }

    pub(super) fn holds_poster(&self, poster: &Arc<RenderImage>) -> bool {
        let buffer = self.shared.buffer.lock().unwrap_or_else(|e| e.into_inner());
        Arc::ptr_eq(&buffer.current.value, poster)
    }

    pub(super) fn buffered_bytes(&self) -> usize {
        let buffer = self.shared.buffer.lock().unwrap_or_else(|e| e.into_inner());
        let playback = if buffer.current.value.stream().is_some() { 0 } else { buffer.current.bytes };
        playback + buffer.queued_bytes
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        if let Ok(mut buffer) = self.shared.buffer.lock() {
            buffer.closed = true;
            self.shared.changed.notify_all();
        }
    }
}
impl ImageStream for Player {
    fn frame(&self, now: Instant, playing: bool) -> StreamFrame {
        let mut buffer = self.shared.buffer.lock().unwrap_or_else(|e| e.into_inner());
        let repaint_after = if playing {
            buffer.paint(now)
        } else {
            buffer.pause();
            None
        };
        let image = buffer.current.value.clone();
        if buffer.can_decode(now) {
            self.shared.changed.notify_one();
        }
        StreamFrame { image, repaint_after }
    }
}

fn frames(download: &Arc<progressive::Download>) -> Result<Option<image::Frames<'static>>, String> {
    let mut reader = download.reader();
    let mut header = [0; 16];
    reader.read_exact(&mut header).map_err(|e| e.to_string())?;
    reader.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    let Ok(format) = image::guess_format(&header) else { return Ok(None) };
    super::animation::frames(BufReader::new(reader), format).map_err(|e| e.to_string())
}
fn fitted_frame(frame: Frame, job: &Job, target: &mut Option<(u32, u32)>) -> Option<Frame> {
    let delay = frame.delay();
    let buffer = frame.into_buffer();
    if buffer.width() == 0 || buffer.height() == 0 {
        return None;
    }
    let buffer = match job
        .aspect
        .map(|ratio| aspect_rect(buffer.width(), buffer.height(), ratio))
    {
        Some((x, y, w, h)) if (w, h) != buffer.dimensions() => {
            image::imageops::crop_imm(&buffer, x, y, w, h).to_image()
        }
        _ => buffer,
    };
    let (w, h) = *target.get_or_insert_with(|| {
        let (mut w, mut h) = fitted(buffer.width(), buffer.height(), job.max_side);
        let pixels = w as f64 * h as f64;
        if pixels > 2_000_000.0 {
            let scale = (2_000_000.0 / pixels).sqrt();
            w = (w as f64 * scale).floor().max(1.0) as u32;
            h = (h as f64 * scale).floor().max(1.0) as u32;
        }
        (w, h)
    });
    let buffer = if buffer.dimensions() == (w, h) {
        buffer
    } else {
        image::imageops::resize(&buffer, w, h, image::imageops::FilterType::Triangle)
    };
    Some(Frame::from_parts(bgra(buffer), 0, 0, delay))
}
fn packet(frame: Frame) -> Packet<Arc<RenderImage>> {
    let delay = gpui::image_frame_duration(frame.delay());
    let bytes = frame.buffer().len();
    Packet {
        value: Arc::new(RenderImage::new(vec![frame])),
        delay,
        bytes,
    }
}

#[test]
fn poster_and_queued_frames_use_the_same_browser_delays() {
    for (encoded_ms, shown_ms) in [(0, 100), (1, 100), (10, 100), (11, 11), (20, 20), (500, 500)] {
        let frame = || Frame::from_parts(
            image::RgbaImage::new(1, 1), 0, 0,
            image::Delay::from_numer_denom_ms(encoded_ms, 1),
        );
        let expected = std::time::Duration::from_millis(shown_ms);
        let (player, _poster) = Player::new(frame());
        assert_eq!(player.shared.buffer.lock().unwrap().current.delay, expected);
        assert_eq!(packet(frame()).delay, expected);
    }
}

/// A pool job only starts this worker; a parked animation never occupies a general image worker.
pub(super) fn start(pool: Arc<Pool>, job: Job) {
    let failure_key = job.key.clone();
    let failure_pool = pool.clone();
    if let Err(error) = std::thread::Builder::new()
        .name("image-animation".into())
        .spawn(move || {
            let bootstrap = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<Option<_>, String> {
                let download = pool.downloads.get(&pool, &job.url).map_err(|e| e.to_string())?;
                let mut target = None;
                let (decoder, first) = match (|| {
                    let Some(mut decoder) = frames(&download)? else { return Ok(None) };
                    let Some(first) = decoder.next() else { return Ok(None) };
                    let first = fitted_frame(first.map_err(|e| e.to_string())?, &job, &mut target)
                        .ok_or("invalid animation frame")?;
                    Ok::<_, String>(Some((decoder, first)))
                })() {
                    Ok(Some(value)) => value,
                    Ok(None) => return Ok(None),
                    Err(error) => {
                        pool.downloads.invalidate(&pool, &job.url, &download);
                        return Err(error);
                    }
                };
                let (player, poster) = Player::new(first);
                let shared = player.shared.clone();
                let _ = pool.done.0.send_blocking(Done {
                    _reservation: None,
                    key: job.key.clone(),
                    image: Some(poster),
                    animated: true,
                    retryable: false,
                    stream: Some(player),
                });
                Ok(Some((download, decoder, shared, target)))
            })).unwrap_or_else(|_| {
                crate::diagnostics::record("Animation decoder panicked before the first frame");
                Err("animation decoder panicked".into())
            });
            let (download, mut decoder, shared, mut target) = match bootstrap {
                Ok(Some(value)) => value,
                result => {
                    let _ = pool.done.0.send_blocking(Done {
                        _reservation: None,
                        key: job.key,
                        image: None,
                        animated: true,
                        retryable: result.is_err(),
                        stream: None,
                    });
                    return;
                }
            };
            let mut pass_frames = 1usize;
            loop {
                {
                    let mut buffer = shared.buffer.lock().unwrap_or_else(|e| e.into_inner());
                    while !buffer.closed && !buffer.can_decode(Instant::now()) {
                        buffer = shared.changed.wait(buffer).unwrap_or_else(|e| e.into_inner());
                    }
                    if buffer.closed {
                        return;
                    }
                }
                match decoder.next() {
                    Some(Ok(frame)) => {
                        let Some(frame) = fitted_frame(frame, &job, &mut target) else {
                            shared.buffer.lock().unwrap().finish();
                            return;
                        };
                        pass_frames += 1;
                        shared.buffer.lock().unwrap().push(packet(frame));
                    }
                    Some(Err(_)) => {
                        shared.buffer.lock().unwrap().finish();
                        return;
                    }
                    None => {
                        if pass_frames < 2 {
                            shared.buffer.lock().unwrap().finish();
                            return;
                        }
                        shared.buffer.lock().unwrap().primed = true;
                        match frames(&download) {
                            Ok(Some(next)) => {
                                decoder = next;
                                pass_frames = 0;
                            }
                            _ => {
                                shared.buffer.lock().unwrap().finish();
                                return;
                            }
                        }
                    }
                }
            }
        })
    {
        let _ = failure_pool.done.0.send_blocking(Done {
            _reservation: None,
            key: failure_key,
            image: None,
            animated: true,
            retryable: true,
            stream: None,
        });
        super::trace_failure(&format!("stream worker: {error}"), "");
    }
}

/// Bundled web effects use the same visibility, timing and bounded frame queue as remote media.
/// No download, disk cache entry, or decoder for a still portrait.
pub(crate) fn local_still(bytes: &'static [u8]) -> Option<Arc<RenderImage>> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::WebP).ok()?;
    Some(Arc::new(RenderImage::new([Frame::new(bgra(image.into_rgba8()))])))
}

pub(crate) fn local_motion(bytes: &'static [u8], repeat: bool) -> Option<(Arc<dyn ImageStream>, Arc<RenderImage>)> {
    let open = move || super::animation::frames(std::io::Cursor::new(bytes), image::ImageFormat::WebP).ok().flatten();
    let convert = |frame: Frame| {
        let delay = frame.delay();
        Frame::from_parts(bgra(frame.into_buffer()), 0, 0, delay)
    };
    let mut decoder = open()?;
    let (player, poster) = Player::new(convert(decoder.next()?.ok()?));
    let shared = player.shared.clone();
    // image::Frames is not Send. Reopen on the worker and skip the posted frame.
    std::thread::Builder::new().name("profile-art".into()).spawn(move || {
        let mut first = true;
        'decode: loop {
            let Some(frames) = open() else { break };
            for frame in frames.skip(usize::from(first)) {
                let Ok(frame) = frame else { break 'decode };
                let mut buffer = shared.buffer.lock().unwrap_or_else(|e| e.into_inner());
                while !buffer.closed && !buffer.can_decode(Instant::now()) {
                    buffer = shared.changed.wait(buffer).unwrap_or_else(|e| e.into_inner());
                }
                if buffer.closed { return; }
                drop(buffer);
                let next = packet(convert(frame));
                shared.buffer.lock().unwrap_or_else(|e| e.into_inner()).push(next);
            }
            if !repeat { break; }
            first = false;
        }
        shared.buffer.lock().unwrap_or_else(|e| e.into_inner()).finish();
    }).ok()?;
    Some((player, poster))
}
