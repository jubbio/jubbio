//! Per-account upload lifetime. Keep one coordinator for an authenticated account;
//! drop it on logout. No global file/session/token cache is used.
use super::*;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

static NEXT_FILE: AtomicU64 = AtomicU64::new(1);
type Key = (u64, String);
type Progress = Arc<dyn Fn(u8) + Send + Sync>;

pub struct UploadFile {
    id: u64,
    file: Arc<Upload>,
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
            width: dimensions.map(|d| d.0 as i64),
            height: dimensions.map(|d| d.1 as i64),
            is_spoiler: false,
            cancelled: Arc::new(AtomicBool::new(false)),
            busy: AtomicBool::new(false),
        }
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
    fn supports(&self, kind: UploadKind) -> Result<bool, ApiError> {
        let mut cache = self.capabilities.lock().unwrap();
        if cache
            .as_ref()
            .is_none_or(|(time, _)| time.elapsed() >= Duration::from_secs(60))
        {
            let capabilities = match get_upload_capabilities(&self.api, None) {
                Ok(value) => value,
                Err(error) if matches!(error.status, Some(404 | 405 | 501)) => UploadCapabilities {
                    enabled: false,
                    forum: false,
                    part_size: 0,
                    max_size: 0,
                    legacy_max_size: 80 * 1024 * 1024,
                },
                Err(error) => return Err(error),
            };
            *cache = Some((Instant::now(), capabilities));
        }
        let capabilities = &cache.as_ref().unwrap().1;
        Ok(capabilities.enabled && (!matches!(kind, UploadKind::Forum) || capabilities.forum))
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
            .try_fold(0u64, |sum, file| sum.checked_add(file.file.bytes.len() as u64))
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
        if !self.supports(kind)? {
            return Err(ApiError::local(crate::i18n::tr("uploads.unavailable")));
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
                session = Some(create_upload_session(
                    &self.api,
                    None,
                    channel_id,
                    &UploadInitRequest {
                        filename: file.file.file_name.clone(),
                        content_type: if file.file.content_type.is_empty() {
                            "application/octet-stream".into()
                        } else {
                            file.file.content_type.clone()
                        },
                        size: i64::try_from(file.file.bytes.len()).map_err(|_| ApiError::local("file too large"))?,
                        width: file.width,
                        height: file.height,
                        is_spoiler: file.is_spoiler,
                    },
                )?);
            }
            let mut session = session.unwrap();
            self.sessions.lock().unwrap().insert(key.clone(), session.id.clone());
            if let Err(error) = check_cancel(file) {
                self.cancel(file)?;
                return Err(error);
            }
            if !matches!(session.status.as_str(), "ready" | "consumed") {
                validate_parts(&session.parts, file.file.bytes.len())?;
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
                    for _ in 0..2 {
                        scope.spawn(||{
                        while !file.cancelled.load(Ordering::Acquire) && failure.lock().unwrap().is_none() {
                            let index=next.fetch_add(1,Ordering::Relaxed);
                            let Some(initial)=queue.get(index) else {break};
                            let mut part=initial.clone();
                            let result=(||{
                                for attempt in 0..3 {
                                    check_cancel(file)?;
                                    let reader_loaded=loaded.clone();let progress=progress.clone();let number=part.number;
                                    let update:Arc<dyn Fn(u64)+Send+Sync>=Arc::new(move|bytes|{
                                        let sum={let mut loaded=reader_loaded.lock().unwrap();loaded.insert(number,bytes);loaded.values().sum::<u64>()};
                                        progress((((completed+sum) as f64/total as f64)*95.0).min(95.0) as u8);
                                    });
                                    match put_part_stream(&self.api,&part,file.file.clone(),file.cancelled.clone(),update){
                                        Ok(())=>return Ok(()),
                                        Err(error)=>{
                                            check_cancel(file)?;
                                            if attempt==2{return Err(error);}
                                            loaded_reset(&loaded,part.number);
                                            if matches!(error.status,Some(401|403)){
                                                let refreshed=refresh_upload_session(&self.api,None,&session.id)?;
                                                let candidate=refreshed.parts.into_iter().find(|value|value.number==part.number).ok_or_else(||ApiError::local("refreshed upload part is missing"))?;
                                                if candidate.offset!=initial.offset||candidate.size!=initial.size{return Err(ApiError::local("upload part range changed"));}
                                                part=candidate;
                                            }
                                            for _ in 0..5*(attempt+1){check_cancel(file)?;std::thread::sleep(Duration::from_millis(100));}
                                        }
                                    }
                                }
                                Err(ApiError::local("upload failed"))
                            })();
                            if let Err(error)=result {let mut failure=failure.lock().unwrap();if failure.is_none(){*failure=Some(error);}break;}
                        }
                    });
                    }
                });
                if let Some(error) = failure.into_inner().unwrap() {
                    return Err(error);
                }
                check_cancel(file)?;
                let result = complete_upload_session(&self.api, None, &session.id)?;
                if result.id != session.id || !matches!(result.status.as_str(), "ready" | "consumed") {
                    return Err(ApiError::local("upload completion is not ready"));
                }
                session.status = result.status;
            }
            check_cancel(file)?;
            completed += file.file.bytes.len() as u64;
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
fn loaded_reset(loaded: &Mutex<HashMap<i64, u64>>, number: i64) {
    loaded.lock().unwrap().insert(number, 0);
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
                loop {
                    let mut line = String::new();
                    assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                drop(reader);
                let body = response.to_string();
                write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
            }
        });
        (api, handle)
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
