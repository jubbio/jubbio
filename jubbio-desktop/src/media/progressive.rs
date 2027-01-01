//! A seekable reader over a growing disk cache. Temporary lack of bytes is never reported as EOF.
use crate::http_log::LoggedSend as _;
use super::{cache_file, Pool};
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Condvar, Mutex, Weak,
    },
};

#[derive(Default)]
pub(super) struct Downloads(Mutex<HashMap<String, Weak<Download>>>);
struct State {
    file: File,
    len: u64,
    complete: bool,
    invalidated: bool,
    error: Option<String>,
}
pub(super) struct Download {
    state: Mutex<State>,
    changed: Condvar,
    temporary: Option<PathBuf>,
}
pub(super) struct Reader {
    download: Arc<Download>,
    position: u64,
}
impl Download {
    pub fn reader(self: &Arc<Self>) -> Reader {
        Reader {
            download: self.clone(),
            position: 0,
        }
    }
}
impl Drop for Download {
    fn drop(&mut self) {
        if let Some(path) = &self.temporary {
            let _ = std::fs::remove_file(path);
        }
    }
}
impl Downloads {
    pub fn invalidate(&self, pool: &Pool, url: &str, failed: &Arc<Download>) {
        let Ok(mut entries) = self.0.lock() else { return };
        let current = entries.get(url).and_then(Weak::upgrade);
        if !current.as_ref().is_some_and(|download| Arc::ptr_eq(download, failed)) {
            return;
        }
        // Hold the download state too, so an in-progress failure cannot publish later.
        let Ok(mut state) = failed.state.lock() else { return };
        state.invalidated = true;
        if let Some(path) = cache_file(pool, url) {
            let _ = std::fs::remove_file(path);
        }
        entries.remove(url);
    }

    pub fn get(&self, pool: &Pool, url: &str) -> io::Result<Arc<Download>> {
        let mut entries = self.0.lock().map_err(|_| io::Error::other("image download lock"))?;
        if let Some(download) = entries.get(url).and_then(Weak::upgrade) {
            return Ok(download);
        }
        entries.retain(|_, download| download.strong_count() > 0);
        let cached = cache_file(pool, url);
        if let Some((file, len)) = cached.as_ref().and_then(|path| {
            super::disk::touch(path);
            let file = File::open(path).ok()?;
            let len = file.metadata().ok()?.len();
            (len > 0).then_some((file, len))
        }) {
            let download = Arc::new(Download {
                state: Mutex::new(State {
                    file,
                    len,
                    complete: true,
                    invalidated: false,
                    error: None,
                }),
                changed: Condvar::new(),
                temporary: None,
            });
            entries.insert(url.to_owned(), Arc::downgrade(&download));
            return Ok(download);
        }
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let directory = cached
            .as_ref()
            .and_then(|path| path.parent())
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let path = directory.join(format!(
            "jubbio-image-{}-{}.part",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        let file = OpenOptions::new().create_new(true).read(true).write(true).open(&path)?;
        let download = Arc::new(Download {
            state: Mutex::new(State {
                file,
                len: 0,
                complete: false,
                invalidated: false,
                error: None,
            }),
            changed: Condvar::new(),
            temporary: Some(path.clone()),
        });
        entries.insert(url.to_owned(), Arc::downgrade(&download));
        let client = pool.client.clone();
        let url = url.to_owned();
        let target = download.clone();
        let spawn = std::thread::Builder::new()
            .name("image-download".into())
            .spawn(move || {
                let result = (|| -> Result<(), String> {
                    let mut response = client
                        .get(&url)
                        .send_logged()
                        .map_err(|e| e.to_string())?
                        .error_for_status()
                        .map_err(|e| e.to_string())?;
                    let mut bytes = [0; 64 * 1024];
                    loop {
                        let count = response.read(&mut bytes).map_err(|e| e.to_string())?;
                        if count == 0 {
                            break;
                        }
                        let mut state = target.state.lock().map_err(|_| "image cache lock")?;
                        state.file.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
                        state.file.write_all(&bytes[..count]).map_err(|e| e.to_string())?;
                        state.len += count as u64;
                        target.changed.notify_all();
                    }
                    let mut state = target.state.lock().map_err(|_| "image cache lock")?;
                    state.file.flush().map_err(|e| e.to_string())?;
                    if let Some(cached) = cached.filter(|_| !state.invalidated) {
                        if std::fs::rename(&path, &cached).is_ok() {
                            if let Some(directory) = cached.parent() {
                                super::disk::stored(directory, state.len);
                            }
                        }
                    }
                    Ok(())
                })();
                if let Ok(mut state) = target.state.lock() {
                    state.complete = true;
                    state.error = result.err();
                    target.changed.notify_all();
                }
            });
        if let Err(error) = spawn {
            let mut state = download
                .state
                .lock()
                .map_err(|_| io::Error::other("image cache lock"))?;
            state.complete = true;
            state.error = Some(error.to_string());
            download.changed.notify_all();
        }
        Ok(download)
    }
}
impl Read for Reader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let mut state = self
            .download
            .state
            .lock()
            .map_err(|_| io::Error::other("image cache lock"))?;
        while self.position >= state.len && !state.complete {
            state = self
                .download
                .changed
                .wait(state)
                .map_err(|_| io::Error::other("image cache lock"))?;
        }
        if self.position >= state.len {
            return if let Some(error) = &state.error {
                Err(io::Error::other(error.clone()))
            } else {
                Ok(0)
            };
        }
        let count = (state.len - self.position).min(out.len() as u64) as usize;
        state.file.seek(SeekFrom::Start(self.position))?;
        let read = state.file.read(&mut out[..count])?;
        self.position += read as u64;
        Ok(read)
    }
}
impl Seek for Reader {
    fn seek(&mut self, seek: SeekFrom) -> io::Result<u64> {
        let (base, offset) = match seek {
            SeekFrom::Start(position) => {
                self.position = position;
                return Ok(position);
            }
            SeekFrom::Current(offset) => (self.position, offset),
            SeekFrom::End(offset) => {
                let mut state = self
                    .download
                    .state
                    .lock()
                    .map_err(|_| io::Error::other("image cache lock"))?;
                while !state.complete {
                    state = self
                        .download
                        .changed
                        .wait(state)
                        .map_err(|_| io::Error::other("image cache lock"))?;
                }
                if let Some(error) = &state.error {
                    return Err(io::Error::other(error.clone()));
                }
                (state.len, offset)
            }
        };
        self.position = base
            .checked_add_signed(offset)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid image seek"))?;
        Ok(self.position)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use image::AnimationDecoder;
    use std::{io::BufReader, sync::mpsc, time::Duration};
    fn fixture(bytes: &[u8]) -> Arc<Download> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "jubbio-stream-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut file = OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&path)
            .unwrap();
        file.write_all(bytes).unwrap();
        Arc::new(Download {
            state: Mutex::new(State {
                file,
                len: bytes.len() as u64,
                complete: false,
                invalidated: false,
                error: None,
            }),
            changed: Condvar::new(),
            temporary: Some(path),
        })
    }
    fn complete(download: &Download, remaining: &[u8]) {
        let mut state = download.state.lock().unwrap();
        state.file.seek(SeekFrom::End(0)).unwrap();
        state.file.write_all(remaining).unwrap();
        state.len += remaining.len() as u64;
        state.complete = true;
        download.changed.notify_all();
    }
    #[test]
    fn growing_reader_waits_instead_of_reporting_eof() {
        let download = fixture(b"abc");
        let mut reader = download.reader();
        let mut first = [0; 3];
        reader.read_exact(&mut first).unwrap();
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut rest = Vec::new();
            reader.read_to_end(&mut rest).unwrap();
            tx.send(rest).unwrap();
        });
        let pending = rx.recv_timeout(Duration::from_millis(30)).is_err();
        complete(&download, b"def");
        assert!(pending);
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), b"def");
        worker.join().unwrap();
        let mut reader = download.reader();
        reader.seek(SeekFrom::End(-3)).unwrap();
        reader.read_exact(&mut first).unwrap();
        assert_eq!(&first, b"def");
    }
    #[test]
    fn gif_first_frame_decodes_before_download_finishes() {
        #[derive(Clone)]
        struct Writer(Arc<Mutex<Vec<u8>>>);
        impl Write for Writer {
            fn write(&mut self, b: &[u8]) -> io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let mut encoder = image::codecs::gif::GifEncoder::new(Writer(bytes.clone()));
        let frame = || {
            image::Frame::from_parts(
                image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255])),
                0,
                0,
                image::Delay::from_numer_denom_ms(50, 1),
            )
        };
        encoder.encode_frame(frame()).unwrap();
        let prefix = bytes.lock().unwrap().len();
        encoder.encode_frame(frame()).unwrap();
        drop(encoder);
        let bytes = bytes.lock().unwrap().clone();
        let download = fixture(&bytes[..prefix]);
        let reader = download.reader();
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            let result = image::codecs::gif::GifDecoder::new(BufReader::new(reader))
                .unwrap()
                .into_frames()
                .next()
                .unwrap()
                .is_ok();
            tx.send(result).unwrap();
        });
        let early = rx.recv_timeout(Duration::from_secs(2));
        complete(&download, &bytes[prefix..]);
        worker.join().unwrap();
        assert_eq!(early, Ok(true), "first frame waited for the entire GIF");
    }
}
