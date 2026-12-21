//! Real local HTTP exchanges through the shared authenticated transport.
use super::*;
use crate::session_refresh::{Access, Session};
use serde_json::json;
use std::{
    io::{BufRead, BufReader, Read, Write},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
};

struct Login {
    pool: std::sync::OnceLock<Client>,
    base: String,
    access: Mutex<Access>,
    refreshes: AtomicUsize,
    failure:Mutex<Option<ApiError>>,
}
impl Session for Login {
    fn rest_pool(&self) -> Option<&std::sync::OnceLock<Client>> { Some(&self.pool) }
    fn base(&self) -> String {
        self.base.clone()
    }
    fn access(&self) -> Result<Access, ApiError> {
        Ok(self.access.lock().unwrap().clone())
    }
    fn refresh(&self, revision: u64) -> Result<Access, ApiError> {
        let mut access = self.access.lock().unwrap();
        if access.revision == revision {
            self.refreshes.fetch_add(1, Ordering::SeqCst);
            if let Some(error)=self.failure.lock().unwrap().clone(){return Err(error);}
            access.token = "fresh-access".into();
            access.revision += 1;
        }
        Ok(access.clone())
    }
    fn sign_out(&self) {}
}
struct Request {
    line: String,
    headers: String,
    body: Vec<u8>,
}
fn fixture(replies: Vec<(u16, Value)>) -> (AppApi, Arc<Login>, std::thread::JoinHandle<Vec<Request>>) {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let session = Arc::new(Login {
        pool: Default::default(),
        base: format!("http://{}", listener.local_addr().unwrap()),
        access: Mutex::new(Access {
            token: "old-access".into(),
            revision: 0,
        }),
        refreshes: AtomicUsize::new(0),
        failure:Mutex::new(None),
    });
    let api = AppApi::for_session(session.clone(), 0).unwrap();
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        for (status, value) in replies {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(std::time::Instant::now() < deadline, "request did not arrive");
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("accept: {error}"),
                }
            };
            // Winsock can inherit nonblocking mode from the listener. Only
            // accept() is polled; read_line must wait for the request bytes.
            socket.set_nonblocking(false).unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut headers = String::new();
            let mut size = 0;
            loop {
                let mut value = String::new();
                assert_ne!(reader.read_line(&mut value).unwrap(), 0);
                if value == "\r\n" {
                    break;
                }
                if let Some(length) = value.to_lowercase().strip_prefix("content-length:") {
                    size = length.trim().parse().unwrap();
                }
                headers.push_str(&value);
            }
            let mut body = vec![0; size];
            reader.read_exact(&mut body).unwrap();
            drop(reader);
            requests.push(Request {
                line,
                headers: headers.to_lowercase(),
                body,
            });
            let body = value.to_string();
            write!(socket,"HTTP/1.1 {status} Response\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
        }
        requests
    });
    (api, session, server)
}

/// Drive a GPUI view against the same loopback transport as the API tests.
pub(crate) fn fixture_session(replies: Vec<Value>) -> (crate::C, impl FnOnce() -> Vec<String>) {
    let (_, session, server) = fixture(replies.into_iter().map(|body| (200, body)).collect());
    (session, move || server.join().unwrap().into_iter().map(|r| r.line).collect())
}

#[test]
fn gateway_redirects_stay_on_the_original_origin() {
    use std::net::TcpListener;
    let gateway = TcpListener::bind("127.0.0.1:0").unwrap();
    let other = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", gateway.local_addr().unwrap());
    let external = format!("http://{}/elsewhere", other.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        for target in ["/on-origin", &external] {
            let (mut socket, _) = gateway.accept().unwrap();
            let mut reader = BufReader::new(&socket);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 0 && line != "\r\n" {
                line.clear();
            }
            write!(socket, "HTTP/1.1 307 Temporary Redirect\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        }
    });
    let api = AppApi::with_base(base, "test-session").unwrap();
    let response = api.client.get(format!("{}/start", api.base())).send().unwrap();
    assert_eq!(response.url().path(), "/on-origin");
    assert_eq!(response.status(), 307);
    server.join().unwrap();
    other.set_nonblocking(true).unwrap();
    assert_eq!(other.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
}

#[test]
fn cold_start_pool_lives_only_in_its_session_and_never_caches_bearer_headers() {
    let (api, session, server) = fixture(vec![(200, json!({})), (200, json!({}))]);
    assert!(session.pool.get().is_some());
    api.get::<Value>("/before", vec![]).unwrap();
    session.refresh(0).unwrap();
    let second = AppApi::for_session(session, 1).unwrap();
    second.get::<Value>("/after", vec![]).unwrap();
    let requests = server.join().unwrap();
    assert!(requests[0].headers.contains("bearer old-access"));
    assert!(requests[1].headers.contains("bearer fresh-access"));
}
#[test]
fn rejected_json_request_is_replayed_once_with_identical_payload_and_fresh_access() {
    let (api, session, server) = fixture(vec![
        (401, json!({"code":"TOKEN_EXPIRED","message":"expired"})),
        (200, json!({"id":"99"})),
    ]);
    let response = api
        .post_message(
            ChatScope::Dm { channel_id: "42" },
            &OutgoingMessage {
                content: "hello".into(),
                nonce: Some("same-nonce".into()),
                reply_to_id: Some("10".into()),
                gif: None,
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(response["id"], "99");
    let requests = server.join().unwrap();
    assert_eq!(requests[0].line, requests[1].line);
    assert_eq!(requests[0].body, requests[1].body);
    assert!(requests[0].headers.contains("authorization: bearer old-access"));
    assert!(requests[1].headers.contains("authorization: bearer fresh-access"));
    assert_eq!(session.refreshes.load(Ordering::SeqCst), 1);
}
#[test]
fn multipart_upload_replays_the_same_boundary_and_file_bytes_after_refresh() {
    let (api, session, server) = fixture(vec![(401, json!({"code":"TOKEN_EXPIRED"})), (200, json!({"id":"1"}))]);
    let upload = crate::rest::Upload::new("a.bin", "application/octet-stream", vec![0, 1, 2, 255]);
    crate::rest::emojis::create_guild_emoji(&api, "42", "emoji", &upload).unwrap();
    let requests = server.join().unwrap();
    assert_eq!(requests[0].body, requests[1].body);
    assert!(requests[1].body.windows(4).any(|bytes| bytes == [0, 1, 2, 255]));
    let content_type = |request: &Request| {
        request
            .headers
            .lines()
            .find(|line| line.starts_with("content-type:"))
            .unwrap()
            .to_owned()
    };
    assert_eq!(content_type(&requests[0]), content_type(&requests[1]));
    assert_eq!(session.refreshes.load(Ordering::SeqCst), 1);
}
#[test]
fn ordinary_permission_denial_does_not_rotate_credentials() {
    let (api, session, server) = fixture(vec![(
        403,
        json!({"code":"MISSING_PERMISSIONS","message":"No permission"}),
    )]);
    let error = api.session_user().err().unwrap();
    assert_eq!(error.status, Some(403));
    assert_eq!(session.refreshes.load(Ordering::SeqCst), 0);
    assert_eq!(server.join().unwrap().len(), 1);
}
#[test]
fn internal_refresh_rejection_never_leaks_raw_token_error_text_to_feature_ui(){
    let (api,session,server)=fixture(vec![(401,json!({"message":"expired"}))]);
    *session.failure.lock().unwrap()=Some(ApiError{status:Some(401),code:Some("REFRESH_TOKEN_INVALID".into()),message:"raw secret refresh error".into(),retry_after:None,details:Value::Null});
    let error=api.session_user().err().unwrap();assert_eq!(error.code.as_deref(),Some("SESSION_INVALID"));assert!(!error.message.contains("raw secret"));assert_eq!(server.join().unwrap().len(),1);
}
#[test]
fn token_rejected_again_does_not_enter_an_infinite_retry_or_expose_the_expiry_text() {
    let (api, session, server) = fixture(vec![
        (401, json!({"message":"secret-expired-text"})),
        (401, json!({"message":"secret-expired-text"})),
    ]);
    let error = api.session_user().err().unwrap();
    assert!(!error.message.contains("secret-expired-text"));
    assert_eq!(session.refreshes.load(Ordering::SeqCst), 1);
    assert_eq!(server.join().unwrap().len(), 2);
}
#[test]
fn public_refresh_and_explicit_other_credentials_never_recurse_into_account_refresh() {
    for public in [true, false] {
        let (api, session, server) = fixture(vec![(401, json!({"message":"denied"}))]);
        let mut request = react::Request::default();
        let endpoint = if public {
            "auth.AuthAPI.refreshToken#1"
        } else {
            "auth.AuthAPI.getMe#1"
        };
        if public {
            request.headers.insert(
                reqwest::header::CONTENT_TYPE,
                reqwest::header::HeaderValue::from_static("application/json"),
            );
            request.body = Some(react::RequestBody::Json(json!({"refresh_token":"manual-refresh"})));
        } else {
            request.headers.insert(
                reqwest::header::AUTHORIZATION,
                reqwest::header::HeaderValue::from_static("Bearer application-specific"),
            );
        }
        assert!(api.execute_react(endpoint, request).unwrap().bytes().is_err());
        assert_eq!(session.refreshes.load(Ordering::SeqCst), 0);
        let requests = server.join().unwrap();
        if public {
            assert!(!requests[0].headers.contains("authorization:"));
        } else {
            assert!(requests[0]
                .headers
                .contains("authorization: bearer application-specific"));
        }
    }
}
