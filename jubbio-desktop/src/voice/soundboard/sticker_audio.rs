use crate::http_log::LoggedSend as _;
use super::{decode_limited, output};
use std::{
    collections::VecDeque,
    io::Read,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::Duration,
};

fn fetch_clip(url: &str) -> Option<Vec<u8>> {
    if !(url.starts_with("https://") || (cfg!(debug_assertions) && url.starts_with("http://localhost:"))) {
        return None;
    }
    static CLIENT: OnceLock<Result<reqwest::blocking::Client, reqwest::Error>> = OnceLock::new();
    let client = CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(8))
                .redirect(reqwest::redirect::Policy::none())
                .build()
        })
        .as_ref()
        .ok()?;
    let mut bytes = Vec::new();
    client
        .get(url)
        .send_logged()
        .ok()?
        .error_for_status()
        .ok()?
        .take(240045)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

// Immutable sticker URLs. Eight 5s mono clips at 24 kHz take at most 3.84 MB.
const CACHE_LIMIT: usize = 8;
type ClipCache = Mutex<VecDeque<(String, Arc<[f32]>)>>;

fn cached_clip(cache: &ClipCache, key: &str, load: impl FnOnce() -> Option<Vec<u8>>) -> Option<Arc<[f32]>> {
    {
        let mut entries = cache.lock().ok()?;
        if let Some(index) = entries.iter().position(|(url, _)| url == key) {
            let (url, clip) = entries.remove(index)?;
            entries.push_front((url, clip.clone()));
            return Some(clip);
        }
    }
    // Do not hold the cache lock across an HTTP request or decoding.
    let bytes = load()?;
    if bytes.len() > 240044 || !bytes.starts_with(b"RIFF") {
        return None;
    }
    let (samples, 24000, 1) = decode_limited(&bytes, Some(5))? else {
        return None;
    };
    let clip: Arc<[f32]> = samples.into();
    let mut entries = cache.lock().ok()?;
    entries.retain(|(url, _)| url != key);
    entries.truncate(CACHE_LIMIT - 1);
    entries.push_front((key.to_owned(), clip.clone()));
    Some(clip)
}

pub(crate) fn play_sticker(url: String, cancel: &AtomicBool) -> Option<()> {
    static CLIPS: ClipCache = Mutex::new(VecDeque::new());
    let stopped = || cancel.load(Ordering::Acquire);
    if stopped() {
        return None;
    }
    let samples = cached_clip(&CLIPS, &url, || crate::media::sticker_audio_bytes(&url, || fetch_clip(&url)))?;
    if stopped() {
        return None;
    }
    output(&samples, 24000, 1, 1.0, stopped).ok()
}

#[test]
fn sticker_audio_cache_reuses_decoded_samples_and_evicts_the_least_recent_clip() {
    let clips = ClipCache::default();
    let load = || Some(include_bytes!(concat!(env!("JUBBIO_SHARED_SRC"), "/data/stickers/9.wav")).to_vec());
    assert!(cached_clip(&clips, "0", || Some(vec![0])).is_none());
    let first = cached_clip(&clips, "0", load).unwrap();
    for i in 1..CACHE_LIMIT {
        cached_clip(&clips, &i.to_string(), load).unwrap();
    }
    let repeat = cached_clip(&clips, "0", || panic!("unexpected second fetch")).unwrap();
    assert!(Arc::ptr_eq(&first, &repeat));
    cached_clip(&clips, "latest", load).unwrap();
    assert!(cached_clip(&clips, "1", || None).is_none());
    assert!(cached_clip(&clips, "0", || None).is_some());
    assert_eq!(clips.lock().unwrap().len(), CACHE_LIMIT);
}

#[test]
fn sticker_pcm_decodes_the_bundled_sound_without_a_device() {
    let data = include_bytes!(concat!(env!("JUBBIO_SHARED_SRC"), "/data/stickers/9.wav"));
    let (samples, rate, channels) = decode_limited(data, Some(5)).unwrap();
    assert_eq!((rate, channels), (24000, 1));
    assert_eq!(samples.len(), 38400);
}
