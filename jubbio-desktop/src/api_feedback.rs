//! The native equivalent of src/api/axios.ts's response interceptors.
//! Only backend `message` values become API toasts; views never invent API toast titles.
use serde_json::Value;
use std::{
    collections::VecDeque,
    future::Future,
    pin::Pin,
    sync::Mutex,
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Default)]
pub struct Options {
    pub skip_toast: bool,
    pub skip_rate_limit: bool,
}
#[derive(Clone, Copy)]
pub enum Owner {
    Scope(u64),
    Session(usize),
}
pub struct Notice {
    owner: Owner,
    kind: NoticeKind,
}
enum NoticeKind {
    Toast { error: bool, message: String, duration: Option<Duration> },
    ModerationDenied { show_dialog: bool },
}
struct Bridge {
    epoch: u64,
    session: Option<usize>,
    queue: VecDeque<Notice>,
    waker: Option<Waker>,
    /// What this layer has just told the user, so a view does not say it a second time.
    shown: VecDeque<(String, Instant)>,
}
static BRIDGE: Mutex<Bridge> = Mutex::new(Bridge {
    epoch: 1,
    session: None,
    queue: VecDeque::new(),
    waker: None,
    shown: VecDeque::new(),
});
const SHOWN_FOR: Duration = Duration::from_secs(3);

/// True when the shared handler has just surfaced this text (it records on the request's own thread,
/// so it is known before the view gets the error back).
pub fn already_shown(text: &str) -> bool {
    !text.is_empty()
        && BRIDGE.lock().unwrap_or_else(|p| p.into_inner()).shown.iter()
            .any(|(shown, at)| shown == text && at.elapsed() < SHOWN_FOR)
}

pub fn epoch() -> u64 {
    BRIDGE.lock().unwrap_or_else(|p| p.into_inner()).epoch
}
pub fn session_key(session: &crate::C) -> usize {
    std::sync::Arc::as_ptr(session) as *const () as usize
}
fn belongs(owner: Owner, bridge: &Bridge) -> bool {
    match owner {
        Owner::Scope(epoch) => epoch == bridge.epoch,
        Owner::Session(key) => Some(key) == bridge.session,
    }
}
pub fn set_session(session: Option<usize>) {
    let mut bridge = BRIDGE.lock().unwrap_or_else(|p| p.into_inner());
    if bridge.session == session {
        return;
    }
    // Login response messages may cross the anonymous -> signed-in transition. Switching away
    // from an existing session invalidates all older responses, including already queued ones.
    if bridge.session.is_some() {
        bridge.epoch += 1;
        bridge.queue.clear();
        bridge.shown.clear();
    }
    bridge.session = session;
}

fn auth_endpoint(path: &str) -> bool {
    [
        "/auth/login",
        "/auth/google",
        "/auth/register",
        "/auth/verify/otp",
        "/auth/2fa/verify-login",
        "/auth/forgot-password",
        "/auth/reset-password",
    ]
    .iter()
    .any(|part| path.contains(part))
}

pub fn classify(
    method: &str,
    path: &str,
    status: u16,
    body: &Value,
    options: Options,
) -> Option<(bool, String, Option<Duration>)> {
    // Intermediate refresh failures/successes are session machinery, not user-facing operations.
    if path.trim_end_matches('/').ends_with("/auth/refresh") {
        return None;
    }
    // Join and review views show localized, account-specific guidance for these errors.
    if crate::rest::guilds::JoinRequirements::is_error(status, body["code"].as_str()) {
        return None;
    }
    let success = (200..300).contains(&status);
    if success
        && path.trim_end_matches('/').ends_with("/auth/login")
        && body["requires2FA"] == true
        && body["userId"]
            .as_u64()
            .is_some_and(|id| id > 0 && id <= 9_007_199_254_740_991)
        && matches!(body["twoFactorMethod"].as_str(), Some("email" | "app"))
    {
        return None;
    }
    let message = body
        .get("message")
        .and_then(Value::as_str)
        .filter(|message| !message.is_empty());
    if !success && status == 429 {
        if options.skip_rate_limit {
            return None;
        }
        if let Some(retry) = body["retry_after"]
            .as_f64()
            .filter(|value| value.is_finite() && *value > 0.0)
        {
            return Some((
                true,
                crate::i18n::format("common.rateLimited", &[("retryAfter", &retry.to_string())]),
                Some(Duration::from_secs_f64(retry.min(10.0))),
            ));
        }
        return message.map(|message| (true, message.to_owned(), None));
    }
    if options.skip_toast {
        return None;
    }
    let message = message?;
    if success {
        if body["success"] == false {
            Some((true, message.to_owned(), None))
        } else if !method.eq_ignore_ascii_case("GET") {
            Some((false, message.to_owned(), None))
        } else {
            None
        }
    } else if status != 404 && (status != 401 || auth_endpoint(path)) {
        Some((true, message.to_owned(), None))
    } else {
        None
    }
}

pub fn response(owner: Owner, method: &str, path: &str, status: u16, body: &[u8], options: Options) {
    if status != 403 && options.skip_toast && options.skip_rate_limit {
        return;
    }
    let Ok(body) = serde_json::from_slice::<Value>(body) else {
        return;
    };
    let kind = if status == 403 && body["code"] == "ACCOUNT_RESTRICTED" {
        if path.trim_end_matches('/').ends_with("/moderation/me") { return; }
        NoticeKind::ModerationDenied { show_dialog: !matches!(method, "GET" | "HEAD" | "OPTIONS") }
    } else {
        let Some((error, message, duration)) = classify(method, path, status, &body, options) else {
            return;
        };
        NoticeKind::Toast { error, message, duration }
    };
    let wake = {
        let mut bridge = BRIDGE.lock().unwrap_or_else(|p| p.into_inner());
        if !belongs(owner, &bridge) {
            return;
        }
        bridge.shown.retain(|(_, at)| at.elapsed() < SHOWN_FOR);
        let toast = match &kind {
            NoticeKind::Toast { error: true, message, .. } => Some(message.as_str()),
            NoticeKind::Toast { .. } => None,
            NoticeKind::ModerationDenied { .. } => Some(""),
        };
        if let Some(toast) = toast {
            // a rate limit is shown in the client's words; the view would repeat the server's
            for text in [Some(toast), body["message"].as_str()].into_iter().flatten() {
                bridge.shown.push_back((text.to_owned(), Instant::now()));
            }
        }
        bridge.queue.push_back(Notice { owner, kind });
        bridge.waker.take()
    };
    if let Some(waker) = wake {
        waker.wake();
    }
}

pub struct Next;
impl Future for Next {
    type Output = Notice;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Notice> {
        let mut bridge = BRIDGE.lock().unwrap_or_else(|p| p.into_inner());
        while let Some(notice) = bridge.queue.pop_front() {
            if belongs(notice.owner, &bridge) {
                return Poll::Ready(notice);
            }
        }
        bridge.waker = Some(cx.waker().clone());
        Poll::Pending
    }
}

impl crate::home::HomeView {
    pub(crate) fn sync_api_feedback(&mut self, cx: &mut gpui::Context<Self>) {
        set_session(self.data().map(|data| session_key(&data.session)));
        if self.api_feedback_task.is_some() {
            return;
        }
        self.api_feedback_task = Some(cx.spawn(async move |this, cx| loop {
            let notice = Next.await;
            if this
                .update(cx, |this, cx| {
                    let current = this.data().map(|data| session_key(&data.session));
                    set_session(current);
                    if match notice.owner {
                        Owner::Session(key) => current != Some(key),
                        Owner::Scope(scope) => scope != epoch(),
                    } {
                        return;
                    }
                    match notice.kind {
                        NoticeKind::ModerationDenied { show_dialog } => this.moderation_rest_denied(show_dialog, cx),
                        NoticeKind::Toast { error, message, duration } => {
                            let kind = if error { crate::auth::ToastKind::Error } else { crate::auth::ToastKind::Success };
                            this.toast_for(kind, &message, "", duration.unwrap_or(Duration::from_secs(4)), cx);
                        }
                    }
                })
                .is_err()
            {
                break;
            }
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn check(method: &str, path: &str, status: u16, body: Value) -> Option<(bool, String, Option<Duration>)> {
        classify(method, path, status, &body, Options::default())
    }
    #[test]
    fn backend_text_is_not_replaced_or_prefixed() {
        let body = json!({"success":true,"message":"Sunucunun kendi mesajı"});
        assert!(check("GET", "/api/v1/friends", 200, body.clone()).is_none());
        for method in ["POST", "PUT", "PATCH", "DELETE"] {
            assert_eq!(
                check(method, "/api/v1/friends", 200, body.clone()).unwrap().1,
                "Sunucunun kendi mesajı"
            );
        }
    }
    #[test]
    fn application_errors_are_reported_even_on_get() {
        assert_eq!(
            check(
                "GET",
                "/api/v1/friends",
                200,
                json!({"success":false,"message":"İzin yok"})
            )
            .unwrap()
            .0,
            true
        );
    }
    #[test]
    fn no_message_means_no_invented_notification() {
        for body in [
            json!({"success":true}),
            json!({"error":"internal"}),
            json!({"message":42}),
            json!(null),
        ] {
            assert!(check("POST", "/api/v1/friends", 500, body).is_none());
        }
    }
    #[test]
    fn auth_failures_and_expected_challenges_are_distinguished() {
        let body = json!({"message":"Şifre hatalı"});
        assert!(check("POST", "/api/v1/auth/login", 401, body.clone()).is_some());
        assert!(check("POST", "/api/v1/auth/2fa/verify-login", 401, body.clone()).is_some());
        assert!(check("GET", "/api/v1/auth/me", 401, body.clone()).is_none());
        assert!(check(
            "POST",
            "/api/v1/auth/login",
            200,
            json!({"success":false,"message":"Kod gerekli","requires2FA":true,"userId":42,"twoFactorMethod":"email"})
        )
        .is_none());
        assert!(check("POST", "/api/v1/auth/refresh", 403, body).is_none());
    }
    #[test]
    fn missing_resources_are_quiet_but_permission_errors_are_not() {
        let body = json!({"message":"Sunucu yanıtı"});
        assert!(check("GET", "/api/v1/guilds/1", 404, body.clone()).is_none());
        assert!(check("GET", "/api/v1/guilds/1", 403, body).unwrap().0);
    }
    #[test]
    fn silent_calls_and_chat_slowmode_keep_the_react_exceptions() {
        let body = json!({"message":"Yanıt","retry_after":25});
        let silent = Options {
            skip_toast: true,
            skip_rate_limit: false,
        };
        assert!(classify("PUT", "/api/v1/auth/me/badges", 200, &body, silent).is_none());
        let rate = classify("POST", "/api/v1/friends", 429, &body, silent).unwrap();
        assert_eq!(rate.2, Some(Duration::from_secs(10)));
        assert!(classify(
            "POST",
            "/api/v1/messages/dm/1",
            429,
            &body,
            Options {
                skip_toast: false,
                skip_rate_limit: true
            }
        )
        .is_none());
    }
    #[test]
    fn a_view_does_not_repeat_what_was_just_shown() {
        let scope = Owner::Scope(epoch());
        response(scope, "POST", "/api/v1/friends", 403, br#"{"message":"tekrar etme"}"#, Options::default());
        response(scope, "POST", "/api/v1/friends", 200, br#"{"message":"oldu"}"#, Options::default());
        response(scope, "POST", "/api/v1/friends", 403, br#"{"message":"sessiz"}"#, Options { skip_toast: true, skip_rate_limit: false });
        assert!(already_shown("tekrar etme"));
        assert!(!already_shown("oldu") && !already_shown("sessiz") && !already_shown(""));
    }
    #[test]
    fn queued_feedback_is_invalidated_when_the_account_changes() {
        set_session(None);
        set_session(Some(101));
        let scope = epoch();
        response(
            Owner::Session(101),
            "POST",
            "/api/v1/friends",
            200,
            br#"{"message":"old"}"#,
            Options::default(),
        );
        set_session(Some(202));
        response(
            Owner::Scope(scope),
            "POST",
            "/api/v1/friends",
            200,
            br#"{"message":"late"}"#,
            Options::default(),
        );
        let mut next = Next;
        let mut context = Context::from_waker(Waker::noop());
        assert!(Pin::new(&mut next).poll(&mut context).is_pending());
        response(
            Owner::Session(202),
            "POST",
            "/api/v1/friends",
            200,
            br#"{"message":"current"}"#,
            Options::default(),
        );
        match Pin::new(&mut next).poll(&mut context) {
            Poll::Ready(Notice { kind: NoticeKind::Toast { message, .. }, .. }) => assert_eq!(message, "current"),
            _ => panic!("current-account response was lost"),
        }
        response(
            Owner::Session(202),
            "POST",
            "/api/v1/channels/123/messages",
            403,
            br#"{"code":"ACCOUNT_RESTRICTED"}"#,
            Options { skip_rate_limit: true, skip_toast: true },
        );
        assert!(matches!(Pin::new(&mut next).poll(&mut context),
            Poll::Ready(Notice { kind: NoticeKind::ModerationDenied { show_dialog: true }, .. })));
        set_session(None);
    }
}
