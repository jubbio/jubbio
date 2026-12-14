//! Real GPU tests only capture a window owned by this test process.
use super::*;
#[path = "media_loopback.rs"]
pub(super) mod media;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::Instant;
use windows_sys::Win32::{
    Foundation::{POINT, RECT, SIZE},
    Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC, DeleteObject, FillRect, GetDC,
        ReleaseDC, SelectObject, StretchDIBits, BITMAPINFO, DIB_RGB_COLORS, SRCCOPY,
    },
    UI::WindowsAndMessaging::*,
};

// A deterministic, textured pan with cuts. The receiver can regenerate
// the original luminance from the frame number without storing any video.
fn motion_gray(x: usize, y: usize) -> u32 {
    let noise = |shift: u32| {
        let n = ((x >> shift) as u32).wrapping_mul(0x9e3779b1) ^ ((y >> shift) as u32).wrapping_mul(0x85ebca77);
        (n ^ (n >> 13)).wrapping_mul(0xc2b2ae3d) >> 24
    };
    12 + (noise(6) * 6 + noise(4) * 4 + noise(2) * 2 + noise(0)) / 15
}

fn motion_offset(id: usize) -> usize {
    (id * 11 + (id / 90) * 753) % 1920
}

pub(super) struct Pattern {
    done: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    height: Arc<AtomicI32>,
    drawn: Arc<std::sync::Mutex<[Option<Instant>; 1024]>>,
    worker: Option<std::thread::JoinHandle<()>>,
    pub(super) source: Source,
}

impl Pattern {
    pub(super) fn start(width: i32, height: i32) -> Self {
        Self::with_detail(width, height, false)
    }

    fn with_detail(width: i32, height: i32, detail: bool) -> Self {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let done = Arc::new(AtomicBool::new(false));
        let stop = done.clone();
        let paused = Arc::new(AtomicBool::new(false));
        let freeze = paused.clone();
        let requested = Arc::new(AtomicI32::new(height));
        let current = requested.clone();
        let drawn = Arc::new(std::sync::Mutex::new([None; 1024]));
        let clock = drawn.clone();
        let worker = std::thread::spawn(move || unsafe {
            use std::ptr::null_mut;
            let window = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                windows_sys::w!("STATIC"),
                windows_sys::w!("Jubbio GPU test"),
                WS_POPUP,
                0,
                0,
                width,
                height,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            assert!(!window.is_null());
            // A background window, without stealing focus or capturing other windows.
            SetWindowPos(
                window,
                HWND_BOTTOM,
                0,
                0,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let mut i = 0;
            let mut msg = std::mem::zeroed();
            let dark = CreateSolidBrush(0x181818);
            let light = CreateSolidBrush(0xeeeeee);
            // A window DC clips to the physical desktop. Back the whole pattern
            // with a bitmap so the far edge of a 4K frame is real on a 1080p host.
            let display = GetDC(window);
            let dc = CreateCompatibleDC(display);
            let bitmap = CreateCompatibleBitmap(display, width, height);
            ReleaseDC(window, display);
            let old = SelectObject(dc, bitmap);
            let motion =
                (std::env::var_os("JUBBIO_TEST_MOTION").is_some() && width == 1920 && height == 1080).then(|| {
                    let mut info = BITMAPINFO::default();
                    info.bmiHeader.biSize = std::mem::size_of_val(&info.bmiHeader) as u32;
                    info.bmiHeader.biWidth = 3840;
                    info.bmiHeader.biHeight = -1080;
                    info.bmiHeader.biPlanes = 1;
                    info.bmiHeader.biBitCount = 32;
                    let pixels: Vec<u32> = (0..3840 * 1080)
                        .map(|i| motion_gray(i % 3840, i / 3840) * 0x010101)
                        .collect();
                    (info, pixels)
                });
            let origin = POINT { x: 0, y: 0 };
            let mut next = Instant::now();
            while !stop.load(Ordering::Acquire) {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if freeze.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(16));
                    next = Instant::now();
                    continue;
                }
                let height = current.load(Ordering::Acquire).clamp(2, height);
                let width = (height * 16 / 9).min(width);
                let size = SIZE { cx: width, cy: height };
                let x = width / 3 + (i * 9) % (width / 3);
                FillRect(
                    dc,
                    &RECT {
                        left: 0,
                        top: 0,
                        right: x,
                        bottom: height,
                    },
                    dark,
                );
                FillRect(
                    dc,
                    &RECT {
                        left: x,
                        top: 0,
                        right: width,
                        bottom: height,
                    },
                    light,
                );
                if let Some((info, pixels)) = &motion {
                    let x = motion_offset(i as usize % 1024) as i32;
                    assert!(
                        StretchDIBits(
                            dc,
                            0,
                            0,
                            width,
                            height,
                            x,
                            0,
                            width,
                            height,
                            pixels.as_ptr().cast(),
                            info,
                            DIB_RGB_COLORS,
                            SRCCOPY
                        ) > 0
                    );
                }
                // Ten large monochrome blocks carry a frame number through the
                // real codec, so age includes capture, transport and decoding.
                for bit in 0..10 {
                    FillRect(
                        dc,
                        &RECT {
                            left: width * bit / 10,
                            top: height / 8,
                            right: width * (bit + 1) / 10,
                            bottom: height / 4,
                        },
                        if i & (1 << bit) != 0 { light } else { dark },
                    );
                }
                if detail {
                    // Two-pixel vertical strokes are lost by a 4x downscale
                    // even if the thumbnail is then enlarged to Full HD.
                    for n in 0..32 {
                        let left = 128 + 4 * n;
                        FillRect(
                            dc,
                            &RECT {
                                left,
                                top: 400,
                                right: left + 2,
                                bottom: 500,
                            },
                            light,
                        );
                    }
                }
                clock.lock().unwrap()[i as usize % 1024] = Some(Instant::now());
                assert_ne!(
                    UpdateLayeredWindow(
                        window,
                        null_mut(),
                        &origin,
                        &size,
                        dc,
                        &origin,
                        0,
                        null_mut(),
                        ULW_OPAQUE
                    ),
                    0
                );
                if i == 0 {
                    tx.send(window as u64).unwrap();
                }
                i += 1;
                next += Duration::from_micros(16_667);
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            DeleteObject(dark);
            DeleteObject(light);
            DestroyWindow(window);
        });
        let id = rx.recv_timeout(Duration::from_secs(4)).unwrap();
        Self {
            done,
            paused,
            height: requested,
            drawn,
            worker: Some(worker),
            source: Source::Screen {
                id,
                name: "pattern".into(),
                window: true,
            },
        }
    }
}

// Only the explicit local test enables CPU load. Leave at least one logical
// processor free and always bound the lifetime, even on a test timeout.
struct Load {
    done: Arc<AtomicBool>,
    workers: Vec<std::thread::JoinHandle<()>>,
}

impl Load {
    fn start(threads: usize) -> Self {
        let done = Arc::new(AtomicBool::new(false));
        let mut load = Load {
            done,
            workers: Vec::new(),
        };
        assert!(threads < std::thread::available_parallelism().unwrap().get());
        for thread in 0..threads {
            let stop = load.done.clone();
            load.workers.push(std::thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(15);
                let mut x = thread as u64 + 1;
                while !stop.load(Ordering::Relaxed) && Instant::now() < deadline {
                    for _ in 0..4096 {
                        x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
                        x ^= x >> 17;
                    }
                    std::hint::black_box(x);
                }
            }));
        }
        load
    }
}

impl Drop for Load {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Release);
        for worker in self.workers.drain(..) {
            worker.join().unwrap();
        }
    }
}

impl Drop for Pattern {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Release);
        self.worker.take().unwrap().join().unwrap();
    }
}

#[test]
#[ignore = "uses the Windows hardware encoder on a test-owned window"]
fn gpu_h264_profiles() {
    let pattern = Pattern::start(1920, 1080);
    let Source::Screen { id, window: true, .. } = pattern.source else {
        unreachable!()
    };
    capture::gpu::test_h264_profiles(id);
}

#[test]
#[ignore = "requires the Windows capture API and a test window"]
fn gpu_local_preview_pressure() {
    let pattern = Pattern::start(1920, 1080);
    let Source::Screen { id, window: true, .. } = pattern.source else {
        unreachable!()
    };
    capture::gpu::test_preview_pressure(id);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "uses only the test window and the Windows hardware H264 encoder"]
async fn gpu_local_preview() {
    let pattern = Pattern::with_detail(1920, 1080, true);
    let mut capture = capture::gpu::start(&pattern.source, VideoLimits::new(1920, 1080, 60, 8000))
        .await
        .expect("GPU startup");
    let track = LocalVideoTrack::create_video_track("screen", capture.source());
    let mut preview = NativeVideoStream::new(capture.local_track(&track).rtc_track());
    for visible in [false, true, false, true] {
        capture.preview_mode(visible, true);
        let start = Instant::now();
        let first = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                let frame = preview.next().await.unwrap();
                if (frame.buffer.width() > 480) == visible {
                    break frame;
                }
            }
        })
        .await
        .expect("preview mode did not change");
        let (width, height) = (first.buffer.width(), first.buffer.height());
        eprintln!(
            "LOCAL visible={visible} {width}x{height} ready_ms={}",
            start.elapsed().as_millis()
        );
        if !visible {
            assert!((476..=480).contains(&width) && (266..=270).contains(&height));
            continue;
        }
        assert!((1916..=1920).contains(&width) && (1076..=1080).contains(&height));
        let buffer = first.buffer.to_i420();
        let (pixels, _, _) = buffer.data();
        let offset = buffer.strides().0 as usize * 450;
        let edges = pixels[offset + 120..offset + 264]
            .windows(2)
            .filter(|p| p[0].abs_diff(p[1]) > 65)
            .count();
        assert!(edges >= 56, "missing fine detail: {edges}/64 edges");
        let until = tokio::time::Instant::now() + Duration::from_secs(2);
        let mut received = 0;
        while let Ok(frame) = tokio::time::timeout_at(until, preview.next()).await {
            assert_eq!(frame.unwrap().buffer.width(), width);
            received += 1;
        }
        eprintln!(
            "LOCAL strokes={edges}/64 fps={:.1} encoder={:?}",
            received as f64 / 2.,
            capture.live()
        );
        assert!(
            received > 75 && received <= 125,
            "unexpected local cadence: {received}/2s"
        );
        assert_eq!(capture.live().0, 1080);
    }
    // A late subscriber should see a static desktop without waiting for input.
    pattern.paused.store(true, Ordering::Release);
    tokio::time::sleep(Duration::from_millis(250)).await;
    let mut late = NativeVideoStream::new(capture.local_track(&track).rtc_track());
    let still = tokio::time::timeout(Duration::from_secs(2), late.next())
        .await
        .expect("no initial frame for a late viewer of a static window")
        .unwrap();
    assert_eq!(still.buffer.width(), 1920);
    drop(late);
    pattern.paused.store(false, Ordering::Release);
    capture.preview_mode(false, false);
    // Drain a possible in-flight frame, then require a quiet track.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let _ = tokio::time::timeout(Duration::from_millis(100), preview.next()).await;
    assert!(tokio::time::timeout(Duration::from_millis(300), preview.next())
        .await
        .is_err());
    capture.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "requires an interactive Windows desktop and a hardware H264 encoder"]
async fn gpu_window_cycles() {
    for h in [720, 1080, 1440, 2160, 720] {
        let w = h * 16 / 9;
        let pattern = Pattern::start(w, h);
        let limits = VideoLimits::new(w.into(), h.into(), 60, 16_000);
        let mut capture = capture::gpu::start(&pattern.source, limits).await.expect("GPU startup");
        let track = LocalVideoTrack::create_video_track("screen", capture.source());
        let mut preview = NativeVideoStream::new(capture.local_track(&track).rtc_track());
        capture.preview_mode(true, false);
        capture.request_key();
        let picture = tokio::time::timeout(Duration::from_secs(3), preview.next())
            .await
            .unwrap()
            .unwrap();
        assert_eq!((picture.buffer.width(), picture.buffer.height()), (w as u32, h as u32));
        let thumb = picture.buffer.to_i420();
        let (pixels, _, _) = thumb.data();
        assert!(
            pixels.iter().any(|v| *v > 160),
            "preview must show the bright half of the pattern"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
        let until = tokio::time::Instant::now() + Duration::from_secs(2);
        let mut count = 0;
        while let Ok(frame) = tokio::time::timeout_at(until, preview.next()).await {
            assert_eq!(frame.unwrap().buffer.height(), h as u32);
            count += 1;
        }
        assert!(count > 0 && count <= 125);
        eprintln!(
            "WGC {w}x{h}, measured {:?}, preview {}x{} fps={:.1}",
            capture.live(),
            picture.buffer.width(),
            picture.buffer.height(),
            count as f64 / 2.
        );
        assert!(!capture.finished());
        assert_eq!(capture.live().0, h as u32);
        assert!(capture.live().1 > 0);
        if h == 2160 {
            // Exercise actual WGC frame-pool resizing separately from changes
            // to the server's quality cap, including a burst during a drag.
            for new_height in [1800, 1620, 1260] {
                pattern.height.store(new_height, Ordering::Release);
                tokio::time::sleep(Duration::from_millis(40)).await;
            }
            for new_height in [720, 1440, 2160] {
                pattern.height.store(new_height, Ordering::Release);
                tokio::time::timeout(Duration::from_secs(4), async {
                    while capture.live().0 != new_height as u32 {
                        assert!(!capture.finished());
                        tokio::time::sleep(Duration::from_millis(25)).await;
                    }
                })
                .await
                .expect("WGC should resume after resizing the shared window");
                tokio::time::timeout(Duration::from_secs(2), async {
                    while preview.next().await.unwrap().buffer.height() != new_height as u32 {}
                })
                .await
                .expect("local view did not follow the window size");
                eprintln!("WGC resized to {new_height}p");
            }
        }
        drop(pattern);
        tokio::time::timeout(Duration::from_secs(3), async {
            while !capture.finished() {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .unwrap();
        assert!(!capture.retry_raw());
        capture.shutdown().await;
    }
    // Do not keep restarting a failing adapter. Exercise both branches on
    // the same source, without ever opening the user's desktop.
    let pattern = Pattern::start(1280, 720);
    let mut capture = capture::gpu::start(&pattern.source, VideoLimits::default())
        .await
        .unwrap();
    capture.gpu_reset_test(true);
    tokio::time::timeout(Duration::from_secs(6), async {
        while capture.gpu_reset_test(false) != 3 {
            assert!(!capture.finished());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        capture.gpu_reset_test(true);
        while !capture.finished() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(capture.retry_raw());
    capture.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "requires interactive Windows and tools/gpu-share/loopback.ps1"]
async fn gpu_livekit_loopback() {
    let mut projection = crate::voice::social::probe::Probe::open().await;
    if std::env::var_os("JUBBIO_LOW_LATENCY_VIDEO").as_deref() == Some(std::ffi::OsStr::new("1")) {
        livekit::webrtc::enable_zero_playout_delay().unwrap();
    }
    let connect = |key| async move {
        let token = std::env::var(key).unwrap();
        tokio::time::timeout(
            Duration::from_secs(15),
            Room::connect("ws://127.0.0.1:17880", &token, RoomOptions::default()),
        )
        .await
        .expect("local room connect timeout")
        .unwrap()
    };
    let (receiver, mut rx) = connect("JUBBIO_TEST_SUBSCRIBE_TOKEN").await;
    let (sender, _events) = connect("JUBBIO_TEST_PUBLISH_TOKEN").await;
    let pattern = Pattern::start(3840, 2160);
    let top = VideoLimits::new(3840, 2160, 60, 20000);
    let (mut capture, track, publication) = publish_gpu_screen(&sender, &pattern.source, top)
        .await
        .expect("GPU publish");
    let remote = tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            if let RoomEvent::TrackSubscribed {
                track: RemoteTrack::Video(v),
                publication,
                ..
            } = rx.recv().await.unwrap()
            {
                assert_eq!(publication.source(), TrackSource::Screenshare);
                break v;
            }
        }
    })
    .await
    .expect("subscription");
    if let Some(p) = &mut projection { p.attach(remote.rtc_track()); }
    let mut stream = NativeVideoStream::new(remote.rtc_track());
    let mut own = NativeVideoStream::new(capture.local_track(&track).rtc_track());
    let stress = std::env::var("JUBBIO_TEST_LOAD_THREADS")
        .ok()
        .map(|s| s.parse::<usize>().unwrap());
    capture.preview_mode(stress.is_none(), false);
    let heights: &[i64] = if stress.is_some() {
        &[2160]
    } else {
        &[2160, 720, 1080, 1440, 2160, 720]
    };
    for (step, &h) in heights.iter().enumerate() {
        if step == 2 {
            let started = Instant::now();
            capture.gpu_reset_test(true);
            tokio::time::timeout(Duration::from_secs(6), async {
                while capture.gpu_reset_test(false) != 3 {
                    assert!(!capture.finished());
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
                // Confirm the remote decoder sees a newly drawn picture from
                // the original window before requesting a different size.
                loop {
                    let f = stream.next().await.unwrap();
                    if f.buffer.height() != 720 {
                        continue;
                    }
                    let yuv = f.buffer.to_i420();
                    let row = yuv.strides().0 as usize * 135;
                    let mut index = 0;
                    for bit in 0..10 {
                        if yuv.data().0[row + (bit * 2 + 1) * 64] > 128 {
                            index |= 1usize << bit;
                        }
                    }
                    if pattern.drawn.lock().unwrap()[index].is_some_and(|stamp| stamp > started) {
                        break;
                    }
                }
            })
            .await
            .expect("reset did not restore video on the existing track");
            eprintln!(
                "Same-track recovery after simulated device reset in {} ms",
                started.elapsed().as_millis()
            );
        }
        let limits = if step == 5 {
            VideoLimits::new(1280, 720, 5, 1500)
        } else {
            VideoLimits::new(h * 16 / 9, h, if h == 720 { 30 } else { 60 }, 20000)
        };
        capture.set_limits(&track, limits).unwrap();
        let mut local_ids = std::collections::BTreeSet::new();
        let mut remote_ids = std::collections::BTreeSet::new();
        let mut local_times = Vec::new();
        let mut frames = 0;
        let mut first = None;
        let mut last_edge = None;
        let mut changes = 0;
        let mut invalid = 0;
        let mut gaps = Vec::new();
        let mut ages = Vec::new();
        let mut previous = None;
        let duration = if stress.is_some() { 8 } else { 3 };
        let mut load = None;
        let mut warmup = None;
        tokio::time::timeout(Duration::from_secs(22), async {
            loop {
                let frame = tokio::select! {
                    frame = stream.next() => frame.expect("video ended"),
                    picture = own.next() => {
                        let frame = picture.expect("local stream ended");
                        if (frame.buffer.width(), frame.buffer.height()) != (limits.width, limits.height) {
                            continue;
                        }
                        let planes = frame.buffer.as_i420().expect("I420 self-view");
                        let row = planes.strides().0 as usize * (3 * h as usize / 16);
                        let mut id = 0;
                        for bit in 0..10 {
                            if planes.data().0[row + (bit * 2 + 1) * limits.width as usize / 20] > 128 {
                                id |= 1usize << bit;
                            }
                        }
                        local_ids.insert(id);
                        local_times.push(Instant::now());
                        continue;
                    }
                };
                let arrival = Instant::now();
                if frame.buffer.height() != h as u32 || frame.buffer.width() != limits.width {
                    continue;
                }
                if let Some(threads) = stress {
                    let t = *warmup.get_or_insert(arrival);
                    if arrival.duration_since(t) < Duration::from_secs(2) {
                        continue;
                    }
                    if load.is_none() {
                        load = Some(Load::start(threads));
                        capture.preview_mode(true, false);
                        continue;
                    }
                    if arrival.duration_since(t) < Duration::from_secs(3) {
                        continue;
                    }
                }
                // Match VideoImage's zero-copy path for decoded I420, otherwise
                // the measurement itself copies 12 MB on every 4K frame.
                let converted;
                let yuv = if let Some(planes) = frame.buffer.as_i420() {
                    planes
                } else {
                    converted = frame.buffer.to_i420();
                    &converted
                };
                let (y, _, _) = yuv.data();
                let width = limits.width as usize;
                let offset = yuv.strides().0 as usize * (h as usize / 2);
                let row = &y[offset..][..width];
                if row[width / 8] >= 85 || row[width * 7 / 8] <= 160 {
                    if invalid < 4 {
                        eprintln!(
                            "Unexpected {h}p luma {} {} at frame {frames}",
                            row[width / 8],
                            row[width * 7 / 8]
                        );
                    }
                    invalid += 1;
                    continue;
                }
                let code = yuv.strides().0 as usize * (3 * h as usize / 16);
                let mut id = 0;
                for bit in 0..10 {
                    if y[code + (bit * 2 + 1) * width / 20] > 128 {
                        id |= 1usize << bit;
                    }
                }
                remote_ids.insert(id);
                if let Some(stamp) = pattern.drawn.lock().unwrap()[id] {
                    ages.push(arrival.saturating_duration_since(stamp).as_millis());
                } else {
                    invalid += 1;
                }
                if let Some(last) = previous {
                    gaps.push(arrival.duration_since(last).as_millis());
                }
                previous = Some(arrival);
                let edge = row.iter().position(|p| *p > 128).unwrap();
                if last_edge.is_some_and(|last| last != edge) {
                    changes += 1;
                }
                last_edge = Some(edge);
                if frames == 0 { if let Some(p) = &projection { p.reset(); } }
                frames += 1;
                if arrival.duration_since(*first.get_or_insert(arrival)) > Duration::from_secs(duration) {
                    break;
                }
            }
        })
        .await
        .expect("decoded video timeout");
        if let Some(p) = &projection { p.report(h as u32).await; }
        let fps = (frames - 1) as f64 / previous.unwrap().duration_since(first.unwrap()).as_secs_f64();
        drop(load);
        assert!(local_times.len() >= 2);
        let local_fps =
            (local_times.len() - 1) as f64 / local_times.last().unwrap().duration_since(local_times[0]).as_secs_f64();
        let matched = remote_ids.intersection(&local_ids).count();
        eprintln!(
            "LOCAL {h}p{} preview={local_fps:.1} remote={fps:.1} common_ids={matched}/{}",
            limits.fps,
            remote_ids.len()
        );
        if limits.fps == 5 {
            assert!((4.0..=6.0).contains(&local_fps) && (4.0..=6.0).contains(&fps));
            assert!(matched * 5 >= remote_ids.len() * 4);
        }
        assert!(invalid == 0 && changes > 5 && !capture.finished());
        assert!(fps <= f64::from(limits.fps) + 5.0, "frame rate limit exceeded");
        ages.sort_unstable();
        gaps.sort_unstable();
        eprintln!("Loopback {h}p received {frames} frames at {fps:.1} fps, {invalid} invalid, {changes} changes, age p50 {} p95 {} ms, gap p95 {} max {} ms, local {:?}, load {:?}",
            ages[ages.len()/2], ages[ages.len()*95/100], gaps[gaps.len()*95/100], gaps.last().unwrap(),capture.live(), stress);
    }
    let sample = capture.gpu_sample().expect("hardware telemetry");
    assert!(sample.average_ms > 0.0);
    let stats = sender.get_stats().await.unwrap();
    let encoders: Vec<_> = stats
        .publisher_stats
        .iter()
        .filter_map(|s| match s {
            livekit::webrtc::stats::RtcStats::OutboundRtp(r) if r.stream.kind == "video" => {
                Some(r.outbound.encoder_implementation.as_str())
            }
            _ => None,
        })
        .collect();
    eprintln!("Publisher {encoders:?}, {sample:?}");
    assert!(encoders.iter().any(|s| s.contains("pre-encoded passthrough")));
    capture.shutdown().await;
    sender
        .local_participant()
        .unpublish_track(&publication.sid())
        .await
        .unwrap();
    sender.close().await.unwrap();
    receiver.close().await.unwrap();
}
