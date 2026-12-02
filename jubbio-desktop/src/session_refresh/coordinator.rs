//! One account's refresh operation, including shared failures and proactive deadlines.
use super::{rejected_refresh, Access};
use crate::api::{ApiError, AuthResponse};
use base64::Engine;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Condvar, Mutex,
};
use std::time::{Duration, Instant, SystemTime};

pub(crate) trait TokenBackend: Send + Sync {
    fn renew(&self, refresh: &str, current: &dyn Fn() -> bool) -> Result<AuthResponse, ApiError>;
    fn rotate(&self, previous: &str, next: &str);
    fn forget(&self, refresh: &str);
    fn revoke(&self, access: &str, refresh: &str);
}
fn inactive() -> ApiError {
    ApiError {
        status: Some(401),
        code: Some("SESSION_INVALID".into()),
        message: crate::i18n::tr("auth.sessionExpired").into(),
        retry_after: None,
        details: serde_json::Value::Null,
    }
}
fn unavailable() -> ApiError {
    ApiError::local(crate::i18n::tr("auth.networkError"))
}

struct Deadline {
    monotonic: Instant,
    wall: SystemTime,
    expires_monotonic: Instant,
    expires_wall: SystemTime,
}
impl Deadline {
    fn new(seconds: Option<u64>, now: Instant, wall: SystemTime) -> Self {
        let lifetime = Duration::from_secs(seconds.unwrap_or(0));
        let lead = Duration::from_secs(60).min(lifetime / 2);
        let delay = lifetime.saturating_sub(lead);
        Self {
            monotonic: now.checked_add(delay).unwrap_or(now),
            wall: wall.checked_add(delay).unwrap_or(wall),
            expires_monotonic: now.checked_add(lifetime).unwrap_or(now),
            expires_wall: wall.checked_add(lifetime).unwrap_or(wall),
        }
    }
    fn due(&self, now: Instant, wall: SystemTime) -> bool {
        now >= self.monotonic || wall >= self.wall
    }
    fn delay(&self) -> Duration {
        self.monotonic
            .saturating_duration_since(Instant::now())
            .min(self.wall.duration_since(SystemTime::now()).unwrap_or_default())
    }
    fn expired(&self) -> bool {
        Instant::now() >= self.expires_monotonic || SystemTime::now() >= self.expires_wall
    }
}
struct Failure {
    until: Instant,
    error: ApiError,
}
struct Tokens {
    access: String,
    refresh: Option<String>,
    revision: u64,
    deadline: Deadline,
    refreshing: bool,
    failure: Option<Failure>,
}
pub(crate) struct TokenCoordinator {
    backend: Arc<dyn TokenBackend>,
    user_id: i64,
    state: Mutex<Tokens>,
    ready: Condvar,
    inactive: AtomicBool,
    watchers:Mutex<Vec<std::sync::mpsc::SyncSender<()>>>,
}
impl TokenCoordinator {
    pub fn new(auth: AuthResponse, user_id: i64, backend: Arc<dyn TokenBackend>) -> Self {
        Self {
            backend,
            user_id,
            state: Mutex::new(Tokens {
                deadline: Deadline::new(auth.expires_in, Instant::now(), SystemTime::now()),
                access: auth.access_token,
                refresh: auth.refresh_token.filter(|value| !value.is_empty()),
                revision: 0,
                refreshing: false,
                failure: None,
            }),
            ready: Condvar::new(),
            inactive: AtomicBool::new(false),
            watchers:Mutex::new(Vec::new()),
        }
    }
    pub fn access(&self) -> Result<Access, ApiError> {
        let state = self.state.lock().map_err(|_| unavailable())?;
        if self.inactive.load(Ordering::Acquire) {
            return Err(inactive());
        }
        let revision = state.revision;
        if !state.deadline.due(Instant::now(), SystemTime::now()) && !state.access.is_empty() {
            return Ok(Access {
                token: state.access.clone(),
                revision,
            });
        }
        if state.refreshing && !state.deadline.expired() && !state.access.is_empty() {
            return Ok(Access {
                token: state.access.clone(),
                revision,
            });
        }
        drop(state);
        match self.refresh(revision) {
            Err(error) if !rejected_refresh(&error) => {
                let state = self.state.lock().map_err(|_| unavailable())?;
                if !self.inactive.load(Ordering::Acquire) && !state.deadline.expired() {
                    Ok(Access {
                        token: state.access.clone(),
                        revision: state.revision,
                    })
                } else {
                    Err(error)
                }
            }
            result => result,
        }
    }
    pub fn renew_if_due(&self) -> Result<Option<Access>, ApiError> {
        let state = self.state.lock().map_err(|_| unavailable())?;
        if self.inactive.load(Ordering::Acquire) {
            return Err(inactive());
        }
        if !state.deadline.due(Instant::now(), SystemTime::now()) {
            return Ok(None);
        }
        let revision = state.revision;
        drop(state);
        self.refresh(revision).map(Some)
    }
    pub fn next_refresh_in(&self) -> Duration {
        let Ok(state) = self.state.lock() else {
            return Duration::from_secs(5);
        };
        if let Some(failure) = &state.failure {
            if failure.until > Instant::now() {
                return failure.until.saturating_duration_since(Instant::now());
            }
        }
        state
            .deadline
            .delay()
            .min(Duration::from_secs(30))
            .max(Duration::from_millis(100))
    }
    pub fn refresh(&self, revision: u64) -> Result<Access, ApiError> {
        let mut state = self.state.lock().map_err(|_| unavailable())?;
        loop {
            if self.inactive.load(Ordering::Acquire) {
                return Err(inactive());
            }
            if state.revision != revision {
                return Ok(Access {
                    token: state.access.clone(),
                    revision: state.revision,
                });
            }
            if let Some(failure) = &state.failure {
                if Instant::now() < failure.until {
                    return Err(failure.error.clone());
                }
            }
            if !state.refreshing {
                break;
            }
            state = self.ready.wait(state).map_err(|_| unavailable())?;
        }
        let Some(refresh) = state.refresh.clone() else {
            self.inactive.store(true, Ordering::Release);
            self.ready.notify_all();self.announce();
            return Err(inactive());
        };
        state.refreshing = true;
        drop(state);
        // No state lock is held while waiting for the network.
        let result = self
            .backend
            .renew(&refresh, &|| !self.inactive.load(Ordering::Acquire))
            .and_then(|auth| {
                validate(&auth, self.user_id)?;
                Ok(auth)
            });
        let mut state = self.state.lock().map_err(|_| unavailable())?;
        state.refreshing = false;
        if self.inactive.load(Ordering::Acquire) {
            self.ready.notify_all();
            drop(state);
            if let Ok(auth) = result {
                if let Some(refresh) = auth.refresh_token {
                    self.backend.revoke(&auth.access_token, &refresh);
                }
            }
            return Err(inactive());
        }
        let result = match result {
            Ok(auth) => {
                if let Some(next) = auth.refresh_token.as_deref().filter(|value| !value.is_empty()) {
                    self.backend.rotate(&refresh, next);
                    state.refresh = Some(next.to_owned());
                }
                state.deadline = Deadline::new(auth.expires_in, Instant::now(), SystemTime::now());
                state.access = auth.access_token;
                state.revision = state.revision.saturating_add(1);
                state.failure = None;
                Ok(Access {
                    token: state.access.clone(),
                    revision: state.revision,
                })
            }
            Err(error) => {
                if rejected_refresh(&error) {
                    self.inactive.store(true, Ordering::Release);
                    self.backend.forget(&refresh);
                }
                state.failure = Some(Failure {
                    until: Instant::now() + Duration::from_secs(5),
                    error: error.clone(),
                });
                Err(error)
            }
        };
        self.ready.notify_all();
        if result.is_ok()||self.inactive.load(Ordering::Acquire){self.announce();}
        if self.inactive.load(Ordering::Acquire) && result.is_ok() {
            return Err(inactive());
        }
        result
    }
    pub fn sign_out(&self) {
        if self.inactive.swap(true, Ordering::AcqRel) {
            return;
        }
        self.ready.notify_all();
        self.announce();
        let credentials = self
            .state
            .lock()
            .ok()
            .map(|state| (state.access.clone(), state.refresh.clone()));
        if let Some((access, Some(refresh))) = credentials {
            self.backend.forget(&refresh);
            self.backend.revoke(&access, &refresh);
        }
    }
    pub fn watch(&self)->std::sync::mpsc::Receiver<()> {
        let (sender,receiver)=std::sync::mpsc::sync_channel(8);
        if let Ok(mut watchers)=self.watchers.lock(){watchers.push(sender);}
        if self.inactive.load(Ordering::Acquire){self.announce();}
        receiver
    }
    fn announce(&self){
        if let Ok(mut watchers)=self.watchers.lock(){watchers.retain(|sender|match sender.try_send(()){Ok(())|Err(std::sync::mpsc::TrySendError::Full(_))=>true,Err(std::sync::mpsc::TrySendError::Disconnected(_))=>false});}
    }
}
pub(crate) fn validate(auth: &AuthResponse, user: i64) -> Result<(), ApiError> {
    if auth.access_token.trim().is_empty() || auth.expires_in.is_none_or(|value| value == 0) {
        return Err(unavailable());
    }
    let lifetime = Duration::from_secs(auth.expires_in.unwrap());
    if Instant::now().checked_add(lifetime).is_none() || SystemTime::now().checked_add(lifetime).is_none() {
        return Err(unavailable());
    }
    let mut pieces = auth.access_token.split('.');
    let _ = pieces.next();
    let claims = pieces
        .next()
        .and_then(|payload| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    // This is an account-consistency check, not local signature verification/authorization.
    let identity = claims
        .as_ref()
        .and_then(|claims| claims.get("userId").or_else(|| claims.get("sub")))
        .and_then(|value| value.as_i64().or_else(|| value.as_str()?.parse().ok()));
    if pieces.next().is_none() || pieces.next().is_some() || identity != Some(user) {
        return Err(ApiError {
            status: Some(401),
            code: Some("SESSION_MISMATCH".into()),
            message: crate::i18n::tr("auth.sessionExpired").into(),
            retry_after: None,
            details: serde_json::Value::Null,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicUsize, Barrier};
    fn auth(user: i64, name: &str) -> AuthResponse {
        let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(serde_json::json!({"userId":user,"name":name}).to_string());
        AuthResponse {
            access_token: format!("e30.{payload}.signature"),
            expires_in: Some(900),
            refresh_token: Some(format!("refresh-{name}")),
        }
    }
    struct Backend {
        calls: AtomicUsize,
        response: Mutex<Result<AuthResponse, ApiError>>,
        rotations: Mutex<Vec<(String, String)>>,
        forgot: AtomicUsize,
        revoked: AtomicUsize,
        gate: Option<Arc<Barrier>>,
    }
    impl Backend {
        fn new(response: Result<AuthResponse, ApiError>) -> Arc<Self> {
            Arc::new(Self {
                calls: AtomicUsize::new(0),
                response: Mutex::new(response),
                rotations: Mutex::new(Vec::new()),
                forgot: AtomicUsize::new(0),
                revoked: AtomicUsize::new(0),
                gate: None,
            })
        }
    }
    impl TokenBackend for Backend {
        fn renew(&self, _: &str, _: &dyn Fn() -> bool) -> Result<AuthResponse, ApiError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if let Some(gate) = &self.gate {
                gate.wait();
                gate.wait();
            }
            self.response.lock().unwrap().clone()
        }
        fn rotate(&self, previous: &str, next: &str) {
            self.rotations.lock().unwrap().push((previous.into(), next.into()));
        }
        fn forget(&self, _: &str) {
            self.forgot.fetch_add(1, Ordering::SeqCst);
        }
        fn revoke(&self, _: &str, _: &str) {
            self.revoked.fetch_add(1, Ordering::SeqCst);
        }
    }
    #[test]
    fn concurrent_rejections_share_success_and_rotation() {
        let backend = Backend::new(Ok(auth(7, "new")));
        let coordinator = Arc::new(TokenCoordinator::new(auth(7, "old"), 7, backend.clone()));
        let barrier = Arc::new(Barrier::new(9));
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let coordinator = coordinator.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    coordinator.refresh(0).unwrap()
                })
            })
            .collect();
        barrier.wait();
        for thread in threads {
            let access = thread.join().unwrap();
            assert_eq!(access.revision, 1);
            assert_eq!(access.token, auth(7, "new").access_token);
        }
        assert_eq!(backend.calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            *backend.rotations.lock().unwrap(),
            vec![("refresh-old".into(), "refresh-new".into())]
        );
    }
    #[test]
    fn concurrent_failures_share_cooldown_without_erasing_the_login() {
        let backend = Backend::new(Err(unavailable()));
        let coordinator = Arc::new(TokenCoordinator::new(auth(7, "old"), 7, backend.clone()));
        let barrier = Arc::new(Barrier::new(9));
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let c = coordinator.clone();
                let b = barrier.clone();
                std::thread::spawn(move || {
                    b.wait();
                    assert!(c.refresh(0).is_err());
                })
            })
            .collect();
        barrier.wait();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(backend.calls.load(Ordering::SeqCst), 1);
        assert_eq!(backend.forgot.load(Ordering::SeqCst), 0);
        assert_eq!(coordinator.access().unwrap().revision, 0);
    }
    #[test]
    fn scheduled_deadlines_use_server_lifetime_and_detect_sleep_clock_gaps() {
        let now = Instant::now();
        let wall = SystemTime::now();
        let deadline = Deadline::new(Some(900), now, wall);
        assert!(!deadline.due(now + Duration::from_secs(839), wall + Duration::from_secs(839)));
        assert!(deadline.due(now + Duration::from_secs(840), wall));
        assert!(deadline.due(now, wall + Duration::from_secs(901)));
        assert!(!Deadline::new(Some(30), now, wall).due(now + Duration::from_secs(1), wall));
    }
    #[test]
    fn due_background_refresh_publishes_once_and_rearms_its_deadline() {
        let backend = Backend::new(Ok(auth(7, "new")));
        let c = TokenCoordinator::new(auth(7, "old"), 7, backend.clone());
        {
            let mut state = c.state.lock().unwrap();
            state.deadline = Deadline::new(
                Some(900),
                Instant::now() - Duration::from_secs(850),
                SystemTime::now() - Duration::from_secs(850),
            );
        }
        assert_eq!(c.renew_if_due().unwrap().unwrap().revision, 1);
        assert!(c.renew_if_due().unwrap().is_none());
        assert_eq!(backend.calls.load(Ordering::SeqCst), 1);
        assert!(c.next_refresh_in() > Duration::from_secs(1));
    }
    #[test]
    fn proactive_failure_uses_valid_access_but_never_uses_expired_access() {
        let backend = Backend::new(Err(unavailable()));
        let c = TokenCoordinator::new(auth(7, "old"), 7, backend.clone());
        {
            let mut state = c.state.lock().unwrap();
            state.deadline = Deadline::new(
                Some(900),
                Instant::now() - Duration::from_secs(850),
                SystemTime::now() - Duration::from_secs(850),
            );
        }
        assert_eq!(c.access().unwrap().revision, 0);
        assert_eq!(backend.calls.load(Ordering::SeqCst), 1);
        {
            let mut state = c.state.lock().unwrap();
            state.deadline = Deadline::new(
                Some(900),
                Instant::now() - Duration::from_secs(1000),
                SystemTime::now() - Duration::from_secs(1000),
            );
        }
        assert!(c.access().is_err());
        assert_eq!(backend.calls.load(Ordering::SeqCst), 1);
    }
    #[test]
    fn permanent_rejection_or_wrong_account_never_publishes_new_credentials() {
        for response in [Err(inactive()), Ok(auth(8, "wrong-user"))] {
            let backend = Backend::new(response);
            let c = TokenCoordinator::new(auth(7, "old"), 7, backend.clone());
            assert!(c.refresh(0).is_err());
            assert!(c.access().is_err());
            assert_eq!(backend.forgot.load(Ordering::SeqCst), 1);
            assert!(backend.rotations.lock().unwrap().is_empty());
        }
    }
    #[test]
    fn logout_during_refresh_discards_and_revokes_the_late_rotation() {
        let gate = Arc::new(Barrier::new(2));
        let backend = Arc::new(Backend {
            calls: AtomicUsize::new(0),
            response: Mutex::new(Ok(auth(7, "new"))),
            rotations: Mutex::new(Vec::new()),
            forgot: AtomicUsize::new(0),
            revoked: AtomicUsize::new(0),
            gate: Some(gate.clone()),
        });
        let c = Arc::new(TokenCoordinator::new(auth(7, "old"), 7, backend.clone()));
        let work = c.clone();
        let thread = std::thread::spawn(move || work.refresh(0));
        gate.wait();
        c.sign_out();
        gate.wait();
        assert!(thread.join().unwrap().is_err());
        assert!(c.access().is_err());
        assert!(backend.rotations.lock().unwrap().is_empty());
        assert_eq!(backend.revoked.load(Ordering::SeqCst), 2);
    }
    #[test]
    fn invalid_expiration_is_rejected_without_fabricating_a_lifetime() {
        let mut value = auth(7, "new");
        for expiry in [None, Some(0), Some(u64::MAX)] {
            value.expires_in = expiry;
            assert!(validate(&value, 7).is_err());
        }
    }
    #[test]
    fn token_watchers_receive_rotation_and_revocation_without_waiting_for_a_timer(){
        let backend=Backend::new(Ok(auth(7,"new")));let c=TokenCoordinator::new(auth(7,"old"),7,backend);
        let events=c.watch();c.refresh(0).unwrap();assert!(events.try_recv().is_ok());
        c.sign_out();assert!(events.try_recv().is_ok());
        let late=c.watch();assert!(late.try_recv().is_ok());
    }
}
