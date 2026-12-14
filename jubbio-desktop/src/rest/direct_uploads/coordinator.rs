//! Per-account upload lifetime. Keep one coordinator for an authenticated account;
//! drop it on logout. No global file/session/token cache is used.
use super::*;
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Seek, SeekFrom},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

static NEXT_FILE: AtomicU64 = AtomicU64::new(1);
type Key = (u64, String);
type Progress = Arc<dyn Fn(u8) + Send + Sync>;

struct DiskFile {
    handle: Mutex<std::fs::File>,
    size: usize,
    modified: std::time::SystemTime,
}

pub struct UploadFile {
    id: u64,
    file: Arc<Upload>,
    disk: Option<DiskFile>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub is_spoiler: bool,
    cancelled: Arc<AtomicBool>,
    busy: AtomicBool,
}
impl UploadFile {
    /// Use the same file for the multipart fallback when prepare returns None.
    pub fn upload(&self) -> &Upload {
        &self.file
    }
    pub fn new(file: Upload) -> Self {
        let dimensions = image::ImageReader::new(std::io::Cursor::new(&file.bytes))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok());
        Self {
            id: NEXT_FILE.fetch_add(1, Ordering::Relaxed),
            file: Arc::new(file),
            disk: None,
            width: dimensions.map(|d| d.0 as i64),
            height: dimensions.map(|d| d.1 as i64),
            is_spoiler: false,
            cancelled: Arc::new(AtomicBool::new(false)),
            busy: AtomicBool::new(false),
        }
    }

    /// Keep the original handle across retries. The path may have been replaced.
    pub(crate) fn from_disk(metadata: Upload, path: &std::path::Path) -> Result<Self, ApiError> {
        let io_error = |e: std::io::Error| ApiError::local(e.to_string());
        let handle = std::fs::File::open(path).map_err(io_error)?;
        let stat = handle.metadata().map_err(io_error)?;
        if !stat.is_file() || stat.len() == 0 || stat.len() > 500 * 1024 * 1024 {
            return Err(ApiError::local(crate::i18n::tr("uploads.failed")));
        }
        let mut upload = Self::new(metadata);
        if let Some((width, height)) = image::ImageReader::new(std::io::BufReader::new(&handle))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok())
        {
            upload.width = Some(width.into());
            upload.height = Some(height.into());
        }
        upload.disk = Some(DiskFile {
            handle: Mutex::new(handle),
            size: stat.len() as usize,
            modified: stat.modified().map_err(io_error)?,
        });
        Ok(upload)
    }

    fn size(&self) -> usize {
        self.disk.as_ref().map_or(self.file.bytes.len(), |file| file.size)
    }

    // Read only the requested range. Release the cursor before network I/O.
    fn part_body(&self, part: &Part, proxy: bool) -> Result<(Part, Arc<Upload>), ApiError> {
        let Some(disk) = &self.disk else {
            return Ok((part.clone(), self.file.clone()));
        };
        if part.size <= 0
            || part.size > (if proxy { 8 } else { 64 }) * 1024 * 1024
            || part.offset < 0
            || part.offset > disk.size as i64 - part.size
        {
            return Err(ApiError::local("invalid file range"));
        }
        let io_error = |e: std::io::Error| ApiError::local(e.to_string());
        let mut handle = disk.handle.lock().unwrap();
        let mut data = vec![0; part.size as usize];
        handle.seek(SeekFrom::Start(part.offset as u64)).map_err(io_error)?;
        handle.read_exact(&mut data).map_err(io_error)?;
        let stat = handle.metadata().map_err(io_error)?;
        if stat.len() != disk.size as u64 || stat.modified().map_err(io_error)? != disk.modified {
            return Err(ApiError::local(crate::i18n::tr("uploads.failed")));
        }
        let mut range = part.clone();
        range.offset = 0;
        Ok((range, Arc::new(Upload::new("", "application/octet-stream", data))))
    }
}
pub struct PreparedUploads {
    pub batch: Batch,
    keys: Vec<(Key, String)>,
}
pub struct UploadCoordinator {
    api: AppApi,
    sessions: Mutex<HashMap<Key, String>>,
    capabilities: Mutex<Option<(Instant, UploadCapabilities)>>,
    files: Mutex<HashMap<u64, std::sync::Weak<Upload>>>,
}
struct Busy<'a>(Vec<&'a UploadFile>);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        for file in &self.0 {
            file.busy.store(false, Ordering::Release);
        }
    }
}
fn check_cancel(file: &UploadFile) -> Result<(), ApiError> {
    if file.cancelled.load(Ordering::Acquire) {
        Err(ApiError::local("upload cancelled"))
    } else {
        Ok(())
    }
}
impl UploadCoordinator {
    pub fn new(api: AppApi) -> Self {
        Self {
            api,
            sessions: Mutex::new(HashMap::new()),
            capabilities: Mutex::new(None),
            files: Mutex::new(HashMap::new()),
        }
    }
    fn capabilities(&self) -> Result<UploadCapabilities, ApiError> {
        let mut cache = self.capabilities.lock().unwrap();
        if cache
            .as_ref()
            .is_none_or(|(time, _)| time.elapsed() >= Duration::from_secs(60))
        {
            let capabilities = match get_upload_capabilities(&self.api, None) {
                Ok(value) => value,
                Err(error) if matches!(error.status, Some(404 | 405 | 501)) => UploadCapabilities {
                    enabled: false,
                    proxy: false,
                    forum: false,
                    part_size: 0,
                    max_size: 0,
                    legacy_max_size: 80 * 1024 * 1024,
                },
                Err(error) => return Err(error),
            };
            *cache = Some((Instant::now(), capabilities));
        }
        Ok(cache.as_ref().unwrap().1.clone())
    }
    /// Run on a worker thread. A small batch returns None for the ordinary multipart path.
    /// Retain the same UploadFile values for retry, then call consumed after the message/post succeeds.
    pub fn prepare(
        &self,
        channel_id: &str,
        files: &[UploadFile],
        kind: UploadKind,
        progress: Progress,
    ) -> Result<Option<PreparedUploads>, ApiError> {
        self.prepare_inner(channel_id, files, kind, progress, 80 * 1024 * 1024)
    }
    fn prepare_inner(
        &self,
        channel_id: &str,
        files: &[UploadFile],
        kind: UploadKind,
        progress: Progress,
        threshold: u64,
    ) -> Result<Option<PreparedUploads>, ApiError> {
        if channel_id.is_empty() {
            return Err(ApiError::local("upload channel_id is required"));
        }
        // Match the web WeakMap lifetime without retaining file bytes or stale sessions.
        let live = {
            let mut tracked = self.files.lock().unwrap();
            tracked.retain(|_, file| file.strong_count() > 0);
            for file in files {
                tracked.insert(file.id, Arc::downgrade(&file.file));
            }
            tracked.keys().copied().collect::<HashSet<_>>()
        };
        self.sessions.lock().unwrap().retain(|key, _| live.contains(&key.0));
        let total = files
            .iter()
            .try_fold(0u64, |sum, file| sum.checked_add(file.size() as u64))
            .ok_or_else(|| ApiError::local("upload size overflow"))?;
        if total <= threshold {
            return Ok(None);
        }
        let last = Mutex::new(0u8);
        let progress: Progress = Arc::new(move |value| {
            let mut previous = last.lock().unwrap();
            if value > *previous {
                *previous = value;
                progress(value);
            }
        });
        let mut guard = Busy(Vec::new());
        for file in files {
            if file
                .busy
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return Err(ApiError::local("file is already uploading"));
            }
            guard.0.push(file);
            file.cancelled.store(false, Ordering::Release);
        }
        let capabilities = self.capabilities()?;
        if !(capabilities.enabled || capabilities.proxy) || matches!(kind, UploadKind::Forum) && !capabilities.forum {
            return Err(ApiError::local(crate::i18n::tr("uploads.unavailable")));
        }
        if total > capabilities.max_size as u64 || files.len() > 10 || files.iter().any(|file| file.size() == 0) {
            return Err(ApiError::local(crate::i18n::tr("uploads.failed")));
        }
        let mut keys = Vec::new();
        let mut ids = Vec::new();
        let mut completed = 0u64;
        for file in files {
            check_cancel(file)?;
            let key = (file.id, channel_id.to_owned());
            let known = self.sessions.lock().unwrap().get(&key).cloned();
            let mut session = match known {
                Some(id) => match get_upload_session(&self.api, None, &id) {
                    Ok(value) => Some(value),
                    Err(error) if matches!(error.status, Some(404 | 410)) => {
                        self.sessions.lock().unwrap().remove(&key);
                        None
                    }
                    Err(error) => return Err(error),
                },
                None => None,
            };
            if session.is_none() {
                check_cancel(file)?;
                let request = UploadInitRequest {
                    proxy: capabilities.proxy,
                    filename: file.file.file_name.clone(),
                    content_type: if file.file.content_type.is_empty() {
                        "application/octet-stream".into()
                    } else {
                        file.file.content_type.clone()
                    },
                    size: i64::try_from(file.size()).map_err(|_| ApiError::local("file too large"))?,
                    width: file.width,
                    height: file.height,
                    is_spoiler: file.is_spoiler,
                };
                session = Some(retry_control(file, true, || {
                    create_upload_session(&self.api, None, channel_id, &request)
                })?);
                if capabilities.proxy && !session.as_ref().unwrap().proxy {
                    return Err(ApiError::local("proxy upload required"));
                }
            }
            let session = session.unwrap();
            self.sessions.lock().unwrap().insert(key.clone(), session.id.clone());
            if let Err(error) = check_cancel(file) {
                self.cancel(file)?;
                return Err(error);
            }
            if !matches!(session.status.as_str(), "ready" | "consumed") {
                validate_parts(&session.parts, file.size())?;
                let loaded = Arc::new(Mutex::new(
                    session
                        .parts
                        .iter()
                        .map(|part| (part.number, if part.done { part.size as u64 } else { 0 }))
                        .collect::<HashMap<_, _>>(),
                ));
                let queue: Vec<_> = session.parts.iter().filter(|part| !part.done).cloned().collect();
                let next = AtomicUsize::new(0);
                let failure = Mutex::new(None);
                std::thread::scope(|scope| {
                    for _ in 0..queue.len().min(if session.proxy { 3 } else { 2 }) {
                        scope.spawn(|| {
                            while failure.lock().unwrap().is_none() && !file.cancelled.load(Ordering::Acquire) {
                                let index = next.fetch_add(1, Ordering::Relaxed);
                                let Some(initial) = queue.get(index) else { break };
                                let reader_loaded = loaded.clone();
                                let progress = progress.clone();
                                let number = initial.number;
                                let update: Arc<dyn Fn(u64) + Send + Sync> = Arc::new(move |bytes| {
                                    let sum = {
                                        let mut loaded = reader_loaded.lock().unwrap();
                                        loaded.insert(number, bytes);
                                        loaded.values().sum::<u64>()
                                    };
                                    progress((((completed + sum) as f64 / total as f64) * 95.0).min(95.0) as u8);
                                });
                                if let Err(error) = self.send_part(file, &session, initial, update) {
                                    failure.lock().unwrap().get_or_insert(error);
                                    break;
                                }
                            }
                        });
                    }
                });
                if let Some(error) = failure.into_inner().unwrap() {
                    return Err(error);
                }
                check_cancel(file)?;
                let deadline = Instant::now() + Duration::from_secs(600);
                loop {
                    let result = retry_control(file, false, || complete_upload_session(&self.api, None, &session.id))?;
                    if result.id != session.id {
                        return Err(ApiError::local("upload completion ID mismatch"));
                    }
                    match result.status.as_str() {
                        "ready" | "consumed" => break,
                        "processing" if Instant::now() < deadline => delay(file, 15)?,
                        _ => return Err(ApiError::local("upload completion is not ready")),
                    }
                }
            }
            check_cancel(file)?;
            completed += file.size() as u64;
            progress(((completed as f64 / total as f64) * 95.0).min(95.0) as u8);
            ids.push(session.id.clone());
            keys.push((key, session.id));
        }
        Ok(Some(PreparedUploads {
            batch: Batch {
                nonce: format!("upload:{}", ids.join(":")),
                ids,
            },
            keys,
        }))
    }
    fn send_part(
        &self,
        file: &UploadFile,
        session: &UploadSession,
        initial: &Part,
        progress: Arc<dyn Fn(u64) + Send + Sync>,
    ) -> Result<(), ApiError> {
        check_cancel(file)?;
        let (mut part, body) = file.part_body(initial, session.proxy)?;
        let proxy_id = session.proxy.then_some(session.id.as_str());
        for attempt in 0..5 {
            check_cancel(file)?;
            let error = match put_part_stream(
                &self.api,
                proxy_id,
                &part,
                body.clone(),
                file.cancelled.clone(),
                progress.clone(),
            ) {
                Ok(()) => return Ok(()),
                Err(error) => error,
            };
            check_cancel(file)?;
            if attempt == 4 || matches!(error.status, Some(400 | 404 | 409 | 410 | 413 | 422)) {
                return Err(error);
            }
            if !session.proxy && matches!(error.status, Some(401 | 403)) {
                let refreshed = refresh_upload_session(&self.api, None, &session.id)?;
                let candidate = refreshed
                    .parts
                    .into_iter()
                    .find(|value| value.number == part.number)
                    .ok_or_else(|| ApiError::local("refreshed upload part is missing"))?;
                if candidate.offset != initial.offset || candidate.size != initial.size {
                    return Err(ApiError::local("upload part range changed"));
                }
                if candidate.done {
                    return Ok(());
                }
                part.url = candidate.url;
            }
            progress(0);
            delay(file, 5 << attempt)?;
        }
        Err(ApiError::local("upload failed"))
    }

    /// Clear only the sessions from this batch, after the message/forum API accepts it.
    pub fn consumed(&self, prepared: PreparedUploads, progress: &dyn Fn(u8)) {
        let mut sessions = self.sessions.lock().unwrap();
        for (key, id) in prepared.keys {
            if sessions.get(&key) == Some(&id) {
                sessions.remove(&key);
            }
        }
        drop(sessions);
        progress(100);
    }
    /// Cancels active streaming reads and deletes all known sessions for this file.
    /// Failed deletes remain cached for a later cancellation/retry, rather than being lost.
    pub fn cancel(&self, file: &UploadFile) -> Result<(), ApiError> {
        file.cancelled.store(true, Ordering::Release);
        let known: Vec<_> = self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .filter(|(key, _)| key.0 == file.id)
            .map(|(key, id)| (key.clone(), id.clone()))
            .collect();
        let mut failure = None;
        for (key, id) in known {
            match cancel_direct_upload(&self.api, None, &id) {
                Ok(()) => {
                    self.sessions.lock().unwrap().remove(&key);
                }
                Err(error) if matches!(error.status, Some(404 | 410)) => {
                    self.sessions.lock().unwrap().remove(&key);
                }
                Err(error) => {
                    if failure.is_none() {
                        failure = Some(error);
                    }
                }
            }
        }
        match failure {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}
fn delay(file: &UploadFile, ticks: usize) -> Result<(), ApiError> {
    for _ in 0..ticks {
        check_cancel(file)?;
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn retry_control<T>(file: &UploadFile, init: bool, run: impl Fn() -> Result<T, ApiError>) -> Result<T, ApiError> {
    for attempt in 0..4 {
        check_cancel(file)?;
        match run() {
            Err(error)
                if error.status == Some(429) || (!init && matches!(error.status, None | Some(408 | 500..=599))) =>
            {
                delay(file, 5 << attempt)?;
            }
            other => return other,
        }
    }
    check_cancel(file)?;
    run()
}

fn validate_parts(parts: &[Part], size: usize) -> Result<(), ApiError> {
    let mut sorted: Vec<_> = parts.iter().collect();
    sorted.sort_by_key(|part| part.offset);
    let mut offset = 0u64;
    let mut seen = HashSet::new();
    for part in sorted {
        if part.number <= 0
            || part.offset < 0
            || part.size <= 0
            || part.offset as u64 != offset
            || !seen.insert(part.number)
        {
            return Err(ApiError::local("invalid upload part layout"));
        }
        offset = offset
            .checked_add(part.size as u64)
            .ok_or_else(|| ApiError::local("upload part overflow"))?;
    }
    if offset != size as u64 {
        return Err(ApiError::local("upload parts do not cover file"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    fn fixture(replies: Vec<(&'static str, serde_json::Value)>) -> (AppApi, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let api = AppApi::with_base(format!("http://{}", listener.local_addr().unwrap()), "test-token").unwrap();
        let handle = std::thread::spawn(move || {
            for (expected, response) in replies {
                let (mut socket, _) = listener.accept().unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let mut reader = BufReader::new(&mut socket);
                let mut request = String::new();
                reader.read_line(&mut request).unwrap();
                assert!(request.starts_with(expected), "{request} expected {expected}");
                let mut length = 0;
                let mut auth = false;
                loop {
                    let mut line = String::new();
                    assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    auth |= line.trim().eq_ignore_ascii_case("authorization: bearer test-token");
                    if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                if expected.starts_with("PUT ") {
                    assert!(auth);
                    assert_eq!(body, [1, 2, 3, 4]);
                }
                drop(reader);
                let body = response.to_string();
                write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
            }
        });
        (api, handle)
    }
    #[test]
    fn gateway_parts_are_authenticated_and_completion_can_be_polled() {
        let session = json!({"id":"123","proxy":true,"status":"pending","parts":[{"number":1,"url":"https://other.invalid","offset":0,"size":4,"done":false}],"expires_at":"2026-12-30T00:00:00Z"});
        let (api, server) = fixture(vec![
            (
                "GET /api/v1/uploads/capabilities ",
                json!({"enabled":false,"proxy":true,"forum":false,"part_size":4,"max_size":500,"legacy_max_size":80}),
            ),
            ("POST /api/v1/uploads/channels/42 ", session),
            ("PUT /api/v1/uploads/123/parts/1 ", json!({})),
            (
                "POST /api/v1/uploads/123/complete ",
                json!({"id":"123","status":"processing"}),
            ),
            (
                "POST /api/v1/uploads/123/complete ",
                json!({"id":"123","status":"ready"}),
            ),
        ]);
        let files = [UploadFile::new(Upload::new("a.txt", "text/plain", vec![1, 2, 3, 4]))];
        let result = UploadCoordinator::new(api)
            .prepare_inner("42", &files, UploadKind::Message, Arc::new(|_| {}), 0)
            .unwrap()
            .unwrap();
        assert_eq!(result.batch.ids, ["123"]);
        server.join().unwrap();
    }

    #[test]
    fn resumes_ready_sessions_caches_capabilities_and_consumes_only_accepted_batches() {
        let session = json!({"id":"s1","status":"uploading","parts":[{"number":1,"url":"https://example-s3.storage.bunnycdn.com/part","offset":0,"size":4,"done":true}],"expires_at":"2026-11-07T00:00:00Z","url":null});
        let mut ready = session.clone();
        ready["status"] = json!("ready");
        let (api, server) = fixture(vec![
            (
                "GET /api/v1/uploads/capabilities ",
                json!({"enabled":true,"forum":true,"part_size":4,"max_size":500,"legacy_max_size":80}),
            ),
            ("POST /api/v1/uploads/channels/42 ", session),
            (
                "POST /api/v1/uploads/s1/complete ",
                json!({"id":"s1","status":"ready","url":null}),
            ),
            ("GET /api/v1/uploads/s1 ", ready),
        ]);
        let manager = UploadCoordinator::new(api);
        let files = [UploadFile::new(Upload::new("a.txt", "text/plain", vec![1, 2, 3, 4]))];
        let progress = Arc::new(Mutex::new(Vec::new()));
        let values = progress.clone();
        let callback: Progress = Arc::new(move |p| values.lock().unwrap().push(p));
        let first = manager
            .prepare_inner("42", &files, UploadKind::Message, callback.clone(), 0)
            .unwrap()
            .unwrap();
        assert_eq!(first.batch.nonce, "upload:s1");
        assert_eq!(manager.sessions.lock().unwrap().len(), 1);
        let second = manager
            .prepare_inner("42", &files, UploadKind::Message, callback, 0)
            .unwrap()
            .unwrap();
        assert_eq!(second.batch.ids, first.batch.ids);
        manager.consumed(second, &|p| progress.lock().unwrap().push(p));
        assert!(manager.sessions.lock().unwrap().is_empty());
        assert_eq!(progress.lock().unwrap().last(), Some(&100));
        server.join().unwrap();
    }
    #[test]
    fn cancellation_marks_file_and_removes_all_channel_sessions() {
        let (api, server) = fixture(vec![("DELETE /api/v1/uploads/one ", json!({"success":true}))]);
        let manager = UploadCoordinator::new(api);
        let file = UploadFile::new(Upload::new("a", "text/plain", vec![1]));
        manager
            .sessions
            .lock()
            .unwrap()
            .insert((file.id, "42".into()), "one".into());
        manager.cancel(&file).unwrap();
        assert!(check_cancel(&file).is_err());
        assert!(manager.sessions.lock().unwrap().is_empty());
        server.join().unwrap();
    }
    #[test]
    fn disk_source_reads_only_the_requested_range_and_detects_changes() {
        let path = std::env::temp_dir().join(format!("jubbio-range-{}.bin", std::process::id()));
        std::fs::write(&path, b"ABCDEFGH").unwrap();
        let file =
            UploadFile::from_disk(Upload::new("file.bin", "application/octet-stream", Vec::new()), &path).unwrap();
        assert!(file.upload().bytes.is_empty());
        let part = Part {
            number: 2,
            offset: 3,
            size: 4,
            ..Default::default()
        };
        let (slice, body) = file.part_body(&part, true).unwrap();
        assert_eq!(slice.offset, 0);
        assert_eq!(body.bytes, b"DEFG");
        std::fs::write(&path, b"modified!").unwrap();
        assert!(file.part_body(&part, true).is_err());
        drop(file);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn invalid_part_layouts_are_rejected_before_upload() {
        let part = Part {
            number: 1,
            url: String::new(),
            offset: 0,
            size: 4,
            done: false,
        };
        assert!(validate_parts(&[part.clone()], 4).is_ok());
        assert!(validate_parts(&[part.clone(), part.clone()], 8).is_err());
        assert!(validate_parts(&[part.clone()], 5).is_err());
        assert!(validate_parts(&[Part { offset: -1, ..part }], 4).is_err());
    }
}
