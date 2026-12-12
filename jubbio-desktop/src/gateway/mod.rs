//! Realtime gateway client.
//!
//! Port of the web gateway: `src/services/websocket/worker/websocket.worker.ts`,
//! `src/services/websocketOpcodes.ts`, `src/services/websocket/readyProtocol.ts`,
//! `src/services/websocket/WebSocketConfigBuilder.ts`.
//!
//! Layout:
//! - Pure protocol functions (frame parsing, payload builders, event parsing,
//!   close-code policy, backoff schedule) have no I/O and are unit-tested.
//! - `Core` is a sans-io state machine. It consumes decoded frames and commands
//!   and returns `Action`s. It never touches a socket.
//! - `Gateway` owns a thread that drives `Core` through a `FrameTransport`.

#![allow(dead_code)]

mod transport;
pub(crate) use transport::connect_first;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Map, Value};

// ---------------------------------------------------------------------------
// Opcodes (web: WebSocketOpcode in websocketOpcodes.ts)
// ---------------------------------------------------------------------------

pub const OP_DISPATCH: i64 = 0;
pub const OP_HEARTBEAT: i64 = 1;
pub const OP_IDENTIFY: i64 = 2;
/// Voice channel join/leave/mute/deafen (web: `WebSocketOpcode.VOICE_STATE_UPDATE`).
pub const OP_VOICE_STATE_UPDATE: i64 = 4;
pub const OP_RESUME: i64 = 6;
pub const OP_RECONNECT: i64 = 7;
pub const OP_INVALID_SESSION: i64 = 9;
pub const OP_HELLO: i64 = 10;
pub const OP_HEARTBEAT_ACK: i64 = 11;

/// Default heartbeat interval until HELLO supplies one (worker: `heartbeatIntervalMs = 45_000`).
pub const DEFAULT_HEARTBEAT_INTERVAL: Duration = Duration::from_millis(45_000);
/// Deadline for HELLO / IDENTIFY / RESUME to complete (worker: `HANDSHAKE_TIMEOUT_MS`).
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_millis(10_000);
/// Reconnect backoff: 1s, 2s, 4s, ... capped at 30s.
pub const BACKOFF_BASE: Duration = Duration::from_secs(1);
pub const BACKOFF_CAP: Duration = Duration::from_secs(30);
/// Wire encoding the web client requests. The server default for binary frames is msgpack.
pub const GATEWAY_ENCODING: &str = "msgpack";

const TOKEN_WAIT_POLL: Duration = Duration::from_millis(200);
const IDLE_POLL: Duration = Duration::from_millis(50);

// ---------------------------------------------------------------------------
// Transport seam
// ---------------------------------------------------------------------------

/// Contract:
/// - `send_text` encodes and sends one JSON payload.
/// - `recv_text` returns one decoded payload, or `Ok(None)` if nothing arrived within
///   the transport's poll window. It must not block indefinitely. `Err` means the socket is dead.
/// - `close_code` returns the close code of the peer's close frame (e.g. 4003), if any.
/// - Wire encoding: the server may send msgpack binary frames (see `GATEWAY_ENCODING`).
///   The transport must decode them to the JSON text this module consumes.
pub trait FrameTransport {
    fn send_text(&mut self, s: &str) -> Result<(), String>;
    fn recv_text(&mut self) -> Result<Option<String>, String>;
    fn close_code(&self) -> Option<u16> {
        None
    }
    fn close(&mut self) {}
}

/// Builds a transport for `url` (a `ws://` or `wss://` URL from `gateway_url`).
pub type TransportFactory = Box<dyn FnMut(&str) -> Result<Box<dyn FrameTransport>, String> + Send>;

pub fn default_transport_factory() -> TransportFactory {
    Box::new(transport::Transport::connect)
}

// ---------------------------------------------------------------------------
// Public event model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionStatus {
    Connecting,
    Connected,
    Disconnected,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MessageCreated {
    pub channel_id: String,
    pub message_id: String,
    pub guild_id: Option<String>,
    pub author_id: Option<String>,
    pub content: String,
    pub nonce: Option<String>,
    /// Full payload, for fields this struct does not model.
    pub raw: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MessageUpdated {
    pub channel_id: String,
    pub message_id: String,
    /// `None` when the payload omits `content` (the web client keeps the old content then).
    pub content: Option<String>,
    pub raw: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MessageDeleted {
    pub channel_id: String,
    pub message_id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypingStart {
    pub channel_id: String,
    pub user_ids: Vec<String>,
    pub names: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PresenceUpdate {
    pub guild_id: Option<String>,
    pub user_id: String,
    /// One of `online`, `idle`, `dnd`, `offline`, `invisible`.
    pub state: String,
    pub raw: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubscriptionAck {
    /// Base kind, e.g. `GUILD_PRESENCE`, `CHANNEL_PRESENCE`, `DM_CHANNEL`.
    pub subscription: String,
    pub request_id: String,
    pub accepted: bool,
    pub error: Option<String>,
    pub retryable: bool,
    pub retry_after_ms: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GatewayEvent {
    Status(ConnectionStatus),
    /// Human-readable transport diagnostic (close reason, handshake timeout, ...).
    Diagnostic(String),
    ReconnectAttempt {
        attempt: u32,
    },
    /// The gateway has no token. The caller must supply one with `Gateway::update_token`.
    TokenRequired(u64),
    /// Terminal error. The gateway stops after emitting this.
    Error(String),
    /// READY / RESUMED / SESSION_START. `data` is the full READY payload.
    Session {
        event_type: String,
        session_id: String,
        data: Value,
    },
    SnapshotReady {
        core: Value,
        parts: BTreeMap<String, Value>,
    },
    MessageCreated(MessageCreated),
    MessageUpdated(MessageUpdated),
    MessageDeleted(MessageDeleted),
    TypingStart(TypingStart),
    PresenceUpdate(PresenceUpdate),
    SubscriptionAck(SubscriptionAck),
    /// Any other dispatch (channel_*, guild_*, member_*, ...). Passed through unparsed.
    Dispatch {
        event_type: String,
        data: Value,
    },
}

// ---------------------------------------------------------------------------
// Frames
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub op: i64,
    /// Event name for op 0 (`t`). Empty strings are treated as absent.
    pub t: Option<String>,
    /// Payload (`d`). `Value::Null` when absent.
    pub d: Value,
    /// Sequence number (`s`). Accepts a number or a digit string.
    pub s: Option<u64>,
}

/// Whether every incoming frame is printed to the terminal: `JUBBIO_LOG_EVENTS=1` (on) / `0` (off); unset, it is on in debug builds.
pub fn event_logging() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| match std::env::var("JUBBIO_LOG_EVENTS") {
        Ok(value) => !matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no" | ""),
        Err(_) => cfg!(debug_assertions),
    })
}

/// One line of the websocket log: `WS:`, the socket it came from and what arrived (text cut at 1200 characters).
pub fn ws_line(source: &str, what: &str) -> String {
    let mut text = what.to_owned();
    if text.chars().count() > 1200 {
        text = text.chars().take(1200).collect::<String>() + "…";
    }
    format!("WS: [{source}] {text}")
}

/// Prints everything that arrives on a websocket, whatever its type (events, heartbeats, pings, closes, frames that do not parse).
pub fn ws_log(source: &str, what: &str) {
    if event_logging() {
        eprintln!("{}", ws_line(source, what));
    }
}

pub fn parse_frame(text: &str) -> Result<Frame, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("invalid JSON frame: {e}"))?;
    parse_frame_value(value)
}

pub fn parse_frame_value(value: Value) -> Result<Frame, String> {
    let op = value
        .get("op")
        .and_then(Value::as_i64)
        .filter(|op| *op >= 0)
        .ok_or_else(|| "frame has no valid op".to_string())?;
    let t = value
        .get("t")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
        .map(str::to_string);
    let d = value.get("d").cloned().unwrap_or(Value::Null);
    let s = value.get("s").and_then(|raw| match raw {
        Value::Number(n) => n.as_u64(),
        Value::String(text) => text.parse::<u64>().ok(),
        _ => None,
    });
    Ok(Frame { op, t, d, s })
}

/// Extracts `(event_type, data)` from a dispatch frame.
/// Supports both `{op:0, t, d}` and the nested `{op:0, d:{type, data}}` form.
pub fn dispatch_of(frame: &Frame) -> Option<(String, Value)> {
    if frame.op != OP_DISPATCH {
        return None;
    }
    if let Some(t) = &frame.t {
        if frame.d.is_null() {
            return None;
        }
        return Some((t.clone(), frame.d.clone()));
    }
    let event_type = frame.d.get("type").and_then(Value::as_str)?;
    let data = frame.d.get("data")?;
    Some((event_type.to_string(), data.clone()))
}

// ---------------------------------------------------------------------------
// Outgoing payload builders
// ---------------------------------------------------------------------------

/// Builds the gateway URL. Mirrors the web worker: `http` -> `ws`, `https` -> `wss`,
/// then appends `encoding=<encoding>`.
pub fn gateway_url(base: &str, encoding: &str) -> Result<String, String> {
    let trimmed = base.trim();
    let address = if let Some(rest) = trimmed.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("ws://{rest}")
    } else if trimmed.starts_with("ws://") || trimmed.starts_with("wss://") {
        trimmed.to_string()
    } else {
        return Err("gateway URL must use ws, wss, http or https".into());
    };
    let mut url = reqwest::Url::parse(&address).map_err(|_| "invalid gateway URL")?;
    if url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return Err("invalid gateway URL credentials or fragment".into());
    }
    let query: Vec<_> = url
        .query_pairs()
        .filter(|(key, _)| key != "encoding")
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    url.set_query(None);
    url.query_pairs_mut()
        .extend_pairs(query)
        .append_pair("encoding", encoding);
    Ok(url.into())
}

pub fn identify_payload(token: &str) -> Value {
    json!({
        "op": OP_IDENTIFY,
        "d": {
            "token": token,
            "ready_supplemental_version": 2,
            "properties": { "os": "web", "browser": "Jubbio", "device": "desktop" }
        }
    })
}

pub fn resume_payload(token: &str, session_id: &str, last_sequence: u64, snapshot_complete: bool) -> Value {
    json!({
        "op": OP_RESUME,
        "d": {
            "token": token,
            "session_id": session_id,
            "last_sequence": last_sequence,
            "ready_supplemental_version": 2,
            "ready_snapshot_complete": snapshot_complete
        }
    })
}

/// Heartbeat carries the last sequence number seen (0 when none).
pub fn heartbeat_payload(last_sequence: u64) -> Value {
    json!({ "op": OP_HEARTBEAT, "d": last_sequence })
}

pub fn dispatch_payload(event_type: &str, data: Value) -> Value {
    json!({ "op": OP_DISPATCH, "t": event_type, "d": data })
}

pub fn presence_payload(state: &str, activities: Option<&Value>) -> Value {
    let mut data = Map::new();
    data.insert("state".to_string(), Value::String(state.to_string()));
    if let Some(activities) = activities {
        data.insert("activities".to_string(), activities.clone());
        // this client owns games (0); the Spotify track is set by the server, other types by other clients
        data.insert("replace_types".to_string(), json!([0]));
    }
    dispatch_payload("update_status", Value::Object(data))
}

// ---------------------------------------------------------------------------
// Policy: backoff, heartbeat, close codes, subscriptions
// ---------------------------------------------------------------------------

/// Delay before reconnect attempt `attempt` (1-based): 1s, 2s, 4s, ... capped at 30s.
/// Attempt 0 is treated as 1.
pub fn backoff_delay(attempt: u32) -> Duration {
    let exponent = attempt.max(1).saturating_sub(1).min(16);
    BACKOFF_BASE.saturating_mul(2u32.pow(exponent)).min(BACKOFF_CAP)
}

/// True when a heartbeat has been unacknowledged for 3 intervals (web: `ACK timeout`).
pub fn heartbeat_timed_out(pending_since: Option<Instant>, now: Instant, interval: Duration) -> bool {
    match pending_since {
        Some(since) => now.saturating_duration_since(since) >= interval.saturating_mul(3),
        None => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    /// Reconnect with backoff.
    Retry,
    /// Token rejected: request a new token, then reconnect.
    RefreshToken,
    /// Rejected for good: stop.
    Terminal,
    /// Server dropped session state: forget the session, then reconnect.
    ClearSession,
}

pub fn close_action(code: Option<u16>) -> CloseAction {
    match code {
        Some(4003) | Some(4004) => CloseAction::RefreshToken,
        Some(1008) | Some(4014) => CloseAction::Terminal,
        Some(4006) => CloseAction::ClearSession,
        _ => CloseAction::Retry,
    }
}

/// Maps a subscribe event name to `(base_kind, is_unsubscribe)`.
/// Matches `^(GUILD_PRESENCE|CHANNEL_PRESENCE|DM_CHANNEL)_(UN)?SUBSCRIBE$`.
pub fn subscription_kind(event_type: &str) -> Option<(String, bool)> {
    let (base, unsubscribe) = if let Some(base) = event_type.strip_suffix("_UNSUBSCRIBE") {
        (base, true)
    } else if let Some(base) = event_type.strip_suffix("_SUBSCRIBE") {
        (base, false)
    } else {
        return None;
    };
    matches!(base, "GUILD_PRESENCE" | "CHANNEL_PRESENCE" | "DM_CHANNEL").then(|| (base.to_string(), unsubscribe))
}

fn subscription_key(event_type: &str, data: &Value) -> Option<String> {
    let (kind, _) = subscription_kind(event_type)?;
    if kind != "CHANNEL_PRESENCE" {
        return Some(kind);
    }
    Some(
        serde_json::to_string(&[
            kind,
            str_field(data, "guild_id").unwrap_or_default(),
            str_field(data, "channel_id").unwrap_or_default(),
        ])
        .expect("string array"),
    )
}

// ---------------------------------------------------------------------------
// Event parsing
// ---------------------------------------------------------------------------

/// Reads an id that may be a string or a number. Empty strings are absent.
/// Some gateway producers encode integer IDs as MessagePack doubles.
pub(crate) fn safe_float_integer(number: &serde_json::Number) -> Option<i64> {
    let value = number.as_f64()?;
    (number.is_f64() && value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_991.0).then_some(value as i64)
}

pub(crate) fn id_string(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Number(n) => Some(safe_float_integer(n).map_or_else(|| n.to_string(), |id| id.to_string())),
        _ => None,
    }
}

fn str_field(value: &Value, key: &str) -> Option<String> {
    id_string(value.get(key))
}

fn first_id(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| str_field(value, key))
}

/// Parses a dispatch into a typed event. Unknown events and payloads that fail to
/// parse become `GatewayEvent::Dispatch` with the original data.
pub fn parse_event(event_type: &str, data: Value) -> GatewayEvent {
    let parsed = match event_type {
        "message_created" | "MESSAGE_CREATED" => parse_message_created(&data).map(GatewayEvent::MessageCreated),
        "message_updated" | "MESSAGE_UPDATED" | "message_update" | "MESSAGE_UPDATE" => parse_message_updated(&data).map(GatewayEvent::MessageUpdated),
        "message_deleted" | "MESSAGE_DELETED" => parse_message_deleted(&data).map(GatewayEvent::MessageDeleted),
        "TYPING_START" | "typing_start" => parse_typing_start(&data).map(GatewayEvent::TypingStart),
        "PRESENCE_UPDATE" | "presence_update" => parse_presence_update(&data).map(GatewayEvent::PresenceUpdate),
        _ => None,
    };
    parsed.unwrap_or_else(|| GatewayEvent::Dispatch {
        event_type: event_type.to_string(),
        data,
    })
}

fn parse_message_created(d: &Value) -> Option<MessageCreated> {
    let channel_id = str_field(d, "channel_id")?;
    let message_id = first_id(d, &["id", "message_id"])?;
    let author_id = d
        .get("author")
        .and_then(|author| first_id(author, &["id"]))
        .or_else(|| first_id(d, &["author_id", "user_id"]));
    Some(MessageCreated {
        channel_id,
        message_id,
        guild_id: str_field(d, "guild_id"),
        author_id,
        content: d.get("content").and_then(Value::as_str).unwrap_or("").to_string(),
        nonce: str_field(d, "nonce"),
        raw: d.clone(),
    })
}

fn parse_message_updated(d: &Value) -> Option<MessageUpdated> {
    Some(MessageUpdated {
        channel_id: str_field(d, "channel_id")?,
        message_id: first_id(d, &["message_id", "id"])?,
        content: d.get("content").and_then(Value::as_str).map(str::to_string),
        raw: d.clone(),
    })
}

fn parse_message_deleted(d: &Value) -> Option<MessageDeleted> {
    Some(MessageDeleted {
        channel_id: str_field(d, "channel_id")?,
        message_id: first_id(d, &["message_id", "id"])?,
    })
}

fn parse_typing_start(d: &Value) -> Option<TypingStart> {
    let mut user_ids: Vec<String> = d
        .get("users")
        .and_then(Value::as_array)
        .map(|users| users.iter().filter_map(|user| str_field(user, "user_id")).collect())
        .unwrap_or_default();
    if user_ids.is_empty() {
        user_ids.extend(str_field(d, "user_id"));
    }
    let names = d["users"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|user| {
            let name = user["display_name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .or_else(|| user["username"].as_str())?;
            Some((str_field(user, "user_id")?, name.to_string()))
        })
        .collect();
    Some(TypingStart {
        channel_id: str_field(d, "channel_id")?,
        user_ids,
        names,
    })
}

fn parse_presence_update(d: &Value) -> Option<PresenceUpdate> {
    Some(PresenceUpdate {
        guild_id: first_id(d, &["guild_id", "guildId"]),
        user_id: first_id(d, &["user_id", "userId"])?,
        state: d.get("state").and_then(Value::as_str)?.to_string(),
        raw: d.clone(),
    })
}

// ---------------------------------------------------------------------------
// Sans-io state machine
// ---------------------------------------------------------------------------

/// Commands from the application to the gateway thread.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    UpdateToken(String, u64),
    /// A transient refresh failure is retried; a permanent rejection stops this account's gateway.
    TokenRefreshFailed {
        revision: u64,
        permanent: bool,
    },
    SetOnline(bool),
    Probe,
    Reconnect,
    FreshSnapshot,
    /// Presence is re-sent after every READY.
    SetPresence {
        state: String,
        activities: Option<Value>,
    },
    /// Web `SEND`: `*_SUBSCRIBE` / `*_UNSUBSCRIBE` are tracked and replayed on reconnect;
    /// anything else is sent only while a session is ready.
    Dispatch {
        t: String,
        d: Value,
    },
    /// A raw opcode frame `{op, d}` with no dispatch `t`, sent only while ready. Web sends voice
    /// join/leave/mute as a top-level `VOICE_STATE_UPDATE` opcode (op 4), not a DISPATCH.
    Raw {
        op: i64,
        d: Value,
    },
}

/// Work `Core` asks the driver to perform.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Send(Value),
    Emit(GatewayEvent),
    /// Tear down the transport and reconnect with backoff.
    Reconnect(String),
    /// No token: wait for `Command::UpdateToken`.
    NeedToken,
    /// Terminal: tear down and stop.
    Stop(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Disconnected,
    /// Socket open, waiting for HELLO and then READY/RESUMED.
    Handshaking,
    Ready,
}

#[derive(Debug, Clone, PartialEq)]
struct Subscription {
    t: String,
    d: Value,
    request_id: Option<String>,
    deadline: Option<Instant>,
    retry_at: Option<Instant>,
    attempts: u32,
    rejections: u32,
}

#[derive(Debug)]
pub struct Core {
    pub token: Option<String>,
    token_revision: u64,
    sent_token_revision: u64,
    pub phase: Phase,
    pub session_id: Option<String>,
    pub last_sequence: u64,
    pub retry_count: u32,
    pub heartbeat_interval: Duration,
    pub server_id: Option<String>,
    pub instance_id: Option<String>,
    pub supports_subscription_ack: bool,
    heartbeat_pending_since: Option<Instant>,
    probe_deadline: Option<Instant>,
    next_heartbeat_at: Option<Instant>,
    handshake_deadline: Option<Instant>,
    ready_since: Option<Instant>,
    presence: Option<(String, Option<Value>)>,
    subscriptions: BTreeMap<String, Subscription>,
    subscription_seq: u64,
    snapshot_complete: bool,
    snapshot: Option<Snapshot>,
    replay: Vec<Frame>,
}

const SNAPSHOT_PARTS: [&str; 3] = ["READY_PRESENCES", "READY_VOICE_STATES", "READY_DM_PREVIEWS"];

#[derive(Debug)]
struct Snapshot {
    deadline: Instant,
    identity: Option<(String, u64)>,
    core: Option<Value>,
    parts: BTreeMap<String, Value>,
    completion_seen: bool,
    buffered: Vec<(Option<u64>, GatewayEvent)>,
}

impl Core {
    pub fn new(token: Option<String>) -> Core {
        Core {
            token: token.filter(|token| !token.trim().is_empty()),
            token_revision: 0,
            sent_token_revision: 0,
            phase: Phase::Disconnected,
            session_id: None,
            last_sequence: 0,
            retry_count: 0,
            heartbeat_interval: DEFAULT_HEARTBEAT_INTERVAL,
            server_id: None,
            instance_id: None,
            supports_subscription_ack: false,
            heartbeat_pending_since: None,
            probe_deadline: None,
            next_heartbeat_at: None,
            handshake_deadline: None,
            ready_since: None,
            presence: None,
            subscriptions: BTreeMap::new(),
            subscription_seq: 0,
            snapshot_complete: false,
            snapshot: None,
            replay: Vec::new(),
        }
    }

    /// The socket opened. Wait for HELLO, with a deadline.
    pub fn on_open(&mut self, now: Instant) -> Vec<Action> {
        self.sent_token_revision = self.token_revision;
        self.phase = Phase::Handshaking;
        self.handshake_deadline = Some(now + HANDSHAKE_TIMEOUT);
        Vec::new()
    }

    /// Feeds one decoded frame.
    pub fn handle_frame(&mut self, frame: &Frame, now: Instant) -> Vec<Action> {
        match frame.op {
            OP_HELLO => self.on_hello(&frame.d, now),
            OP_HEARTBEAT_ACK => self.on_heartbeat_ack(now),
            OP_HEARTBEAT => vec![self.heartbeat(now)],
            OP_RECONNECT => vec![Action::Reconnect("Server requested reconnect".to_string())],
            OP_INVALID_SESSION => self.on_invalid_session(&frame.d, now),
            OP_DISPATCH => self.on_dispatch(frame, now),
            _ => Vec::new(),
        }
    }

    /// The transport failed or closed. `code` is the peer's close code, if any.
    pub fn on_transport_closed(&mut self, code: Option<u16>, reason: &str) -> Vec<Action> {
        match close_action(code) {
            CloseAction::RefreshToken => self.reject_token(),
            CloseAction::Terminal => vec![Action::Stop(reason.to_string())],
            CloseAction::ClearSession => {
                self.clear_session();
                vec![Action::Reconnect(reason.to_string())]
            }
            CloseAction::Retry => vec![Action::Reconnect(reason.to_string())],
        }
    }

    /// Timer-driven work: handshake deadline and heartbeat schedule.
    pub fn tick(&mut self, now: Instant) -> Vec<Action> {
        if self.phase == Phase::Disconnected {
            return Vec::new();
        }
        if self.snapshot.as_ref().is_some_and(|snapshot| now >= snapshot.deadline) {
            return vec![Action::Reconnect("READY snapshot timeout".into())];
        }
        if let Some(deadline) = self.handshake_deadline {
            if self.phase != Phase::Ready && now >= deadline {
                return vec![Action::Reconnect("Handshake timeout".to_string())];
            }
        }
        if heartbeat_timed_out(self.heartbeat_pending_since, now, self.heartbeat_interval) {
            return vec![Action::Reconnect("Heartbeat ACK timeout".to_string())];
        }
        if self.probe_deadline.is_some_and(|deadline| now >= deadline) {
            return vec![Action::Reconnect("Connection probe ACK timeout".into())];
        }
        let mut actions = Vec::new();
        if let Some(at) = self.next_heartbeat_at.filter(|at| now >= *at) {
            self.next_heartbeat_at = Some(now + self.heartbeat_interval);
            if now.duration_since(at) >= self.heartbeat_interval.saturating_mul(2) && self.phase == Phase::Ready {
                actions.extend(self.probe(now));
            } else {
                actions.push(self.heartbeat(now));
            }
        }
        let mut retry = Vec::new();
        let mut timed_out = false;
        for (kind, entry) in &self.subscriptions {
            if entry.deadline.is_some_and(|deadline| now >= deadline) {
                if entry.attempts >= 3 {
                    return vec![Action::Reconnect("Subscription processor is unresponsive".into())];
                }
                timed_out = true;
                retry.push(kind.clone());
            } else if entry.retry_at.is_some_and(|deadline| now >= deadline) {
                retry.push(kind.clone());
            }
        }
        if timed_out {
            actions.extend(self.probe(now));
        }
        for kind in retry {
            actions.extend(self.send_subscription(&kind, now));
        }
        actions
    }

    fn heartbeat(&mut self, now: Instant) -> Action {
        self.heartbeat_pending_since.get_or_insert(now);
        Action::Send(heartbeat_payload(self.last_sequence))
    }

    fn probe(&mut self, now: Instant) -> Option<Action> {
        if self.phase != Phase::Ready || self.probe_deadline.is_some() {
            return None;
        }
        self.probe_deadline = Some(now + HANDSHAKE_TIMEOUT);
        Some(self.heartbeat(now))
    }

    /// Handles an application command.
    pub fn handle_command(&mut self, command: Command) -> Vec<Action> {
        match command {
            Command::Probe => self.probe(Instant::now()).into_iter().collect(),
            Command::Reconnect => vec![Action::Reconnect("Connection retry requested".into())],
            Command::FreshSnapshot => {
                self.clear_session();
                vec![Action::Reconnect("Fresh snapshot requested".into())]
            }
            Command::UpdateToken(token, revision) => {
                if revision < self.token_revision || token.trim().is_empty() {
                    return Vec::new();
                }
                self.token = Some(token);
                self.token_revision = revision;
                Vec::new()
            }
            Command::TokenRefreshFailed { .. } | Command::SetOnline(_) => Vec::new(),
            Command::SetPresence { state, activities } => {
                let activities =
                    activities.or_else(|| self.presence.as_ref().and_then(|(_, activities)| activities.clone()));
                let payload = if self.phase == Phase::Ready {
                    Some(presence_payload(&state, activities.as_ref()))
                } else {
                    None
                };
                self.presence = Some((state, activities));
                payload.map(Action::Send).into_iter().collect()
            }
            Command::Dispatch { t, d } => self.on_outgoing(t, d, Instant::now()),
            Command::Raw { op, d } => {
                if self.phase == Phase::Ready {
                    vec![Action::Send(json!({ "op": op, "d": d }))]
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// Clears transport-scoped state. The session id is kept so a RESUME can be attempted.
    pub fn retire(&mut self) {
        if self.snapshot.is_some() {
            self.clear_session();
        }
        self.phase = Phase::Disconnected;
        self.heartbeat_pending_since = None;
        self.probe_deadline = None;
        self.next_heartbeat_at = None;
        self.handshake_deadline = None;
        self.ready_since = None;
        self.replay.clear();
        for subscription in self.subscriptions.values_mut() {
            subscription.request_id = None;
            subscription.deadline = None;
            subscription.retry_at = None;
            subscription.attempts = 0;
            subscription.rejections = 0;
        }
    }

    /// Counts a reconnect attempt and returns its 1-based number.
    pub fn schedule_retry(&mut self) -> u32 {
        self.retry_count = self.retry_count.saturating_add(1);
        self.retry_count
    }

    fn on_hello(&mut self, d: &Value, now: Instant) -> Vec<Action> {
        self.supports_subscription_ack = d.get("subscription_ack").and_then(Value::as_bool).unwrap_or(false);
        self.server_id = str_field(d, "server_id");
        self.instance_id = str_field(d, "instance_id");
        if let Some(ms) = str_field(d, "heartbeat_interval")
            .and_then(|ms| ms.parse::<u64>().ok())
            .filter(|ms| (1..=600_000).contains(ms))
        {
            self.heartbeat_interval = Duration::from_millis(ms);
        }
        self.phase = Phase::Handshaking;
        self.next_heartbeat_at = Some(now + self.heartbeat_interval);
        match (self.session_id.clone(), self.token.clone()) {
            (_, None) => vec![Action::NeedToken],
            (Some(session_id), Some(token)) => {
                self.sent_token_revision = self.token_revision;
                self.handshake_deadline = Some(now + HANDSHAKE_TIMEOUT);
                vec![Action::Send(resume_payload(
                    &token,
                    &session_id,
                    self.last_sequence,
                    self.snapshot_complete,
                ))]
            }
            (None, Some(_)) => self.identify(now),
        }
    }

    fn identify(&mut self, now: Instant) -> Vec<Action> {
        let Some(token) = self.token.clone() else {
            return vec![Action::NeedToken];
        };
        self.sent_token_revision = self.token_revision;
        self.handshake_deadline = Some(now + HANDSHAKE_TIMEOUT);
        vec![Action::Send(identify_payload(&token))]
    }

    fn on_heartbeat_ack(&mut self, now: Instant) -> Vec<Action> {
        self.heartbeat_pending_since = None;
        self.probe_deadline = None;
        // A brief READY followed by a disconnect keeps its backoff, to avoid reconnect storms.
        if let Some(ready) = self.ready_since {
            if now.saturating_duration_since(ready) >= self.heartbeat_interval.saturating_mul(2) {
                self.retry_count = 0;
            }
        }
        Vec::new()
    }

    fn on_invalid_session(&mut self, d: &Value, now: Instant) -> Vec<Action> {
        let reason = d
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("Invalid session")
            .to_string();
        if reason.to_ascii_lowercase().contains("token") {
            return self.reject_token();
        }
        // A dispatch failure must not reset an authenticated session.
        if self.phase == Phase::Ready {
            return vec![Action::Emit(GatewayEvent::Diagnostic(reason))];
        }
        if self.session_id.is_some() {
            self.clear_session();
            return self.identify(now);
        }
        vec![Action::Reconnect(reason)]
    }

    fn reject_token(&mut self) -> Vec<Action> {
        if self.sent_token_revision != self.token_revision && self.token.is_some() {
            // The connected transport authenticated before REST rotated the token.
            return vec![Action::Reconnect("Gateway credentials updated".into())];
        }
        self.token = None;
        vec![Action::NeedToken]
    }

    fn on_dispatch(&mut self, frame: &Frame, now: Instant) -> Vec<Action> {
        let Some((event_type, data)) = dispatch_of(frame) else {
            return Vec::new();
        };
        let is_session = matches!(event_type.as_str(), "READY" | "RESUMED" | "SESSION_START");
        if is_session {
            if str_field(&data, "session_id").is_none() {
                return Vec::new();
            }
            let lost = data["requires_sync"] == true
                || (data["sequence_gap"]["has_gap"] == true
                    && str_field(&data, "missed_events")
                        .and_then(|n| n.parse::<u64>().ok())
                        .unwrap_or(0)
                        > 0);
            if event_type == "RESUMED"
                && lost
                && !(data["ready_snapshot_required"] == true && data["ready_supplemental_version"] == 2)
            {
                self.clear_session();
                return vec![Action::Reconnect("Resume requires a new READY snapshot".into())];
            }
            self.last_sequence = frame
                .s
                .unwrap_or(if event_type == "RESUMED" { self.last_sequence } else { 0 });
            let resumed = event_type == "RESUMED";
            let mut actions = self.on_session(event_type, data, now);
            let replay = std::mem::take(&mut self.replay);
            if resumed {
                for frame in replay {
                    actions.extend(self.on_dispatch(&frame, now));
                }
            }
            return actions;
        }
        if self.phase == Phase::Handshaking && self.session_id.is_some() {
            if self.replay.len() >= 4096 {
                self.clear_session();
                return vec![Action::Reconnect("RESUME replay buffer full".into())];
            }
            // Commit replay only after the server accepts RESUME.
            self.handshake_deadline = Some(now + HANDSHAKE_TIMEOUT);
            self.replay.push(frame.clone());
            return Vec::new();
        }
        if self.phase != Phase::Ready {
            return Vec::new();
        }
        if let Some(seq) = frame.s {
            self.last_sequence = self.last_sequence.max(seq);
        }
        if event_type == "SUBSCRIPTION_ACK" {
            return self.on_subscription_ack(&data, now);
        }
        let mut actions: Vec<_> = notification_ack(&event_type, &data).into_iter().collect();
        actions.extend(self.on_snapshot_event(event_type, data, frame.s));
        actions
    }

    fn on_snapshot_event(&mut self, event_type: String, data: Value, sequence: Option<u64>) -> Vec<Action> {
        let is_core = event_type == "READY_SUPPLEMENTAL";
        let is_complete = event_type == "READY_SUPPLEMENTAL_COMPLETE";
        let is_part = SNAPSHOT_PARTS.contains(&event_type.as_str());
        let Some(snapshot) = self.snapshot.as_mut() else {
            // No active v2 snapshot (the server sent READY inline / v1 style). The supplemental
            // PARTS still arrive separately — React applies them to the already-hydrated records
            // (readyHydration.ts `apply`), so emit each part as a normal dispatch instead of
            // dropping it. Dropping READY_DM_PREVIEWS is why DM `last_message` previews were empty.
            if is_part {
                return vec![Action::Emit(parse_event(&event_type, data))];
            }
            if is_complete || (is_core && data["ready_supplemental_version"] == 2) {
                return Vec::new();
            }
            if is_core {
                self.snapshot_complete = true;
                return vec![Action::Emit(GatewayEvent::SnapshotReady {
                    core: data,
                    parts: BTreeMap::new(),
                })];
            }
            return vec![Action::Emit(parse_event(&event_type, data))];
        };
        if !(is_core || is_part || is_complete) {
            if snapshot.buffered.len() >= 4096 {
                return vec![Action::Reconnect("READY snapshot event buffer full".into())];
            }
            snapshot.buffered.push((sequence, parse_event(&event_type, data)));
            return Vec::new();
        }
        let identity = str_field(&data, "snapshot_id")
            .zip(str_field(&data, "snapshot_sequence").and_then(|s| s.parse::<u64>().ok()));
        if data["ready_supplemental_version"] != 2 || identity.is_none() {
            return Vec::new();
        }
        if is_core {
            let valid_parts = data["pending_events"].as_array().is_some_and(|parts| {
                parts.len() == SNAPSHOT_PARTS.len()
                    && SNAPSHOT_PARTS.iter().all(|part| parts.iter().any(|v| v == *part))
            });
            if snapshot.identity.is_some() || !valid_parts {
                return Vec::new();
            }
            snapshot.identity = identity;
            snapshot.core = Some(data);
        } else if snapshot.identity != identity {
            return Vec::new();
        } else if is_complete {
            if snapshot.completion_seen {
                return Vec::new();
            }
            snapshot.completion_seen = true;
        } else {
            if !matches!(data["status"].as_str(), Some("ok" | "error")) || snapshot.parts.contains_key(&event_type) {
                return Vec::new();
            }
            snapshot.parts.insert(event_type, data);
        }

        if snapshot.completion_seen && snapshot.parts.len() == SNAPSHOT_PARTS.len() {
            let baseline = snapshot.identity.as_ref().map_or(0, |(_, seq)| *seq);
            let Some(core) = snapshot.core.take() else {
                return Vec::new();
            };
            let mut actions = vec![Action::Emit(GatewayEvent::SnapshotReady {
                core,
                parts: std::mem::take(&mut snapshot.parts),
            })];
            actions.extend(
                snapshot
                    .buffered
                    .drain(..)
                    .filter(|(seq, _)| seq.is_none_or(|seq| seq > baseline))
                    .map(|(_, event)| Action::Emit(event)),
            );
            self.snapshot = None;
            self.snapshot_complete = true;
            self.last_sequence = self.last_sequence.max(baseline);
            return actions;
        }
        Vec::new()
    }

    fn on_session(&mut self, event_type: String, data: Value, now: Instant) -> Vec<Action> {
        let Some(session_id) = str_field(&data, "session_id") else {
            return Vec::new();
        };
        self.session_id = Some(session_id.clone());
        self.phase = Phase::Ready;
        self.ready_since = Some(now);
        self.handshake_deadline = None;
        if event_type != "RESUMED" || data["ready_snapshot_required"] == true || !self.snapshot_complete {
            self.snapshot_complete = false;
            self.snapshot = (data["ready_supplemental_version"] == 2).then(|| Snapshot {
                deadline: now + Duration::from_secs(30),
                identity: None,
                core: None,
                parts: BTreeMap::new(),
                completion_seen: false,
                buffered: Vec::new(),
            });
        }
        let mut out = vec![Action::Emit(GatewayEvent::Status(ConnectionStatus::Connected))];
        out.push(Action::Emit(GatewayEvent::Session {
            event_type,
            session_id,
            data,
        }));
        if let Some((state, activities)) = self.presence.clone() {
            out.push(Action::Send(presence_payload(&state, activities.as_ref())));
        }
        let mut kinds: Vec<String> = self.subscriptions.keys().cloned().collect();
        kinds.sort_by_key(|key| {
            match self
                .subscriptions
                .get(key)
                .and_then(|entry| subscription_kind(&entry.t))
                .map(|(kind, _)| kind)
                .as_deref()
            {
                Some("GUILD_PRESENCE") => 0,
                Some("DM_CHANNEL") => 1,
                _ => 2,
            }
        });
        for kind in &kinds {
            if let Some(action) = self.send_subscription(kind, now) {
                out.push(action);
            }
        }
        out
    }

    fn on_subscription_ack(&mut self, d: &Value, now: Instant) -> Vec<Action> {
        let (Some(subscription), Some(request_id)) = (str_field(d, "subscription"), str_field(d, "request_id")) else {
            return Vec::new();
        };
        let key = self
            .subscriptions
            .iter()
            .find(|(_, entry)| {
                subscription_kind(&entry.t).is_some_and(|(kind, _)| kind == subscription)
                    && entry.request_id.as_deref() == Some(request_id.as_str())
            })
            .map(|(key, _)| key.clone());
        let Some(entry) = key.and_then(|key| self.subscriptions.get_mut(&key)) else {
            return Vec::new();
        };
        if entry.request_id.as_deref() != Some(request_id.as_str()) {
            return Vec::new();
        }
        entry.request_id = None;
        entry.deadline = None;
        entry.attempts = 0;
        let accepted = d["accepted"] == true;
        let retryable = d["retryable"] == true;
        let retry_after_ms = d["retry_after_ms"].as_u64();
        if accepted {
            entry.rejections = 0;
        } else if retryable {
            let delay = retry_after_ms
                .filter(|ms| *ms > 0)
                .map(|ms| ms.min(600_000))
                .unwrap_or_else(|| (2_000u64 << entry.rejections.min(4)).min(30_000));
            entry.rejections = entry.rejections.saturating_add(1);
            entry.retry_at = Some(now + Duration::from_millis(delay));
        }
        let reassert_channels = subscription == "GUILD_PRESENCE" && accepted;
        let mut actions = vec![Action::Emit(GatewayEvent::SubscriptionAck(SubscriptionAck {
            subscription,
            request_id,
            accepted,
            error: d.get("error").and_then(Value::as_str).map(str::to_string),
            retryable,
            retry_after_ms,
        }))];
        // A guild switch clears the gateway's channel consumers. Reassert all surviving readers.
        if reassert_channels {
            let keys: Vec<_> = self
                .subscriptions
                .iter()
                .filter(|(_, entry)| subscription_kind(&entry.t).is_some_and(|(kind, _)| kind == "CHANNEL_PRESENCE"))
                .map(|(key, _)| key.clone())
                .collect();
            for key in keys {
                actions.extend(self.send_subscription(&key, now));
            }
        }
        actions
    }

    fn on_outgoing(&mut self, t: String, d: Value, now: Instant) -> Vec<Action> {
        if let Some((_, unsubscribe)) = subscription_kind(&t) {
            let kind = subscription_key(&t, &d).expect("known subscription");
            if unsubscribe {
                // A delayed cleanup must not remove a newer target.
                if let Some(previous) = self.subscriptions.get(&kind) {
                    if !same_target(&previous.d, &d) {
                        return Vec::new();
                    }
                }
                self.subscriptions.remove(&kind);
                return if self.phase == Phase::Ready {
                    vec![Action::Send(dispatch_payload(&t, d))]
                } else {
                    Vec::new()
                };
            }
            self.subscriptions.insert(
                kind.clone(),
                Subscription {
                    t,
                    d,
                    request_id: None,
                    deadline: None,
                    retry_at: None,
                    attempts: 0,
                    rejections: 0,
                },
            );
            return if self.phase == Phase::Ready {
                self.send_subscription(&kind, now).into_iter().collect()
            } else {
                Vec::new()
            };
        }
        if self.phase == Phase::Ready {
            vec![Action::Send(dispatch_payload(&t, d))]
        } else {
            Vec::new()
        }
    }

    fn send_subscription(&mut self, kind: &str, now: Instant) -> Option<Action> {
        self.subscription_seq = self.subscription_seq.wrapping_add(1);
        let request_id = self.subscription_seq.to_string();
        let entry = self.subscriptions.get_mut(kind)?;
        entry.retry_at = None;
        entry.attempts = entry.attempts.saturating_add(1);
        entry.deadline = self.supports_subscription_ack.then(|| {
            now + HANDSHAKE_TIMEOUT
                .saturating_mul(1 << (entry.attempts - 1).min(2))
                .min(Duration::from_secs(30))
        });
        entry.request_id = Some(request_id.clone());
        let mut data = entry.d.clone();
        if let Value::Object(map) = &mut data {
            map.insert("request_id".to_string(), Value::String(request_id));
        }
        Some(Action::Send(dispatch_payload(&entry.t, data)))
    }

    fn clear_session(&mut self) {
        self.session_id = None;
        self.last_sequence = 0;
        self.snapshot = None;
        self.snapshot_complete = false;
        self.replay.clear();
    }
}

fn notification_ack(kind: &str, data: &Value) -> Option<Action> {
    if !matches!(
        kind,
        "message_created" | "notification:message" | "notification:mention"
    ) {
        return None;
    }
    let message = str_field(data, "message_id")
        .or_else(|| str_field(&data["message"], "id"))
        .or_else(|| str_field(data, "id"))?;
    let channel = str_field(data, "channel_id")?;
    Some(Action::Send(dispatch_payload(
        "NOTIFICATION_ACK",
        json!({ "message_id": message, "channel_id": channel }),
    )))
}

fn same_target(a: &Value, b: &Value) -> bool {
    a.get("guild_id") == b.get("guild_id") && a.get("channel_id") == b.get("channel_id")
}

// ---------------------------------------------------------------------------
// Driver thread
// ---------------------------------------------------------------------------

enum Outcome {
    Reconnect(String),
    NeedToken,
    Stop(String),
    Shutdown,
}

struct Runner {
    url: String,
    factory: TransportFactory,
    events: SyncSender<GatewayEvent>,
    commands: Receiver<Command>,
    shutdown: Arc<AtomicBool>,
    core: Core,
    token_announced: bool,
    token_retry_at: Option<Instant>,
    token_failures: u32,
    online: bool,
    terminal: bool,
    network_available: bool,
    network_check_at: Instant,
    overloaded: bool,
    last_poll_wall: std::time::SystemTime,
}

impl Runner {
    fn stopping(&self) -> bool {
        self.shutdown.load(Ordering::SeqCst)
    }

    fn emit(&mut self, event: GatewayEvent) {
        match self.events.try_send(event) {
            Ok(()) => {}
            Err(mpsc::TrySendError::Disconnected(_)) => self.shutdown.store(true, Ordering::SeqCst),
            Err(mpsc::TrySendError::Full(_)) => {
                // Never block heartbeat behind a stalled UI. Rebuild authoritative state after draining.
                self.overloaded = true;
                self.core.clear_session();
            }
        }
    }

    fn run(mut self) {
        while !self.stopping() {
            self.drain_idle_commands();
            self.check_network();
            if self.terminal {
                break;
            }
            if !self.online || !self.network_available {
                self.idle(TOKEN_WAIT_POLL);
                continue;
            }
            if self.core.token.is_none() {
                if self.token_retry_at.is_some_and(|at| Instant::now() >= at) {
                    self.token_announced = false;
                    self.token_retry_at = None;
                }
                if !self.token_announced {
                    self.emit(GatewayEvent::TokenRequired(self.core.token_revision));
                    self.token_announced = true;
                }
                self.idle(TOKEN_WAIT_POLL);
                continue;
            }
            self.token_announced = false;

            self.emit(GatewayEvent::Status(ConnectionStatus::Connecting));
            if self.overloaded {
                self.overloaded = false;
                self.idle(Duration::from_secs(1));
                continue;
            }
            let outcome = match (self.factory)(&self.url) {
                Ok(mut transport) => {
                    let outcome = self.session(transport.as_mut());
                    transport.close();
                    outcome
                }
                Err(err) => Outcome::Reconnect(format!("connect failed: {err}")),
            };

            match outcome {
                Outcome::Shutdown => break,
                Outcome::Stop(reason) => {
                    self.emit(GatewayEvent::Error(reason));
                    break;
                }
                Outcome::NeedToken => continue,
                Outcome::Reconnect(reason) => {
                    self.emit(GatewayEvent::Diagnostic(reason));
                    let attempt = self.core.schedule_retry();
                    self.emit(GatewayEvent::ReconnectAttempt { attempt });
                    let delay = backoff_delay(attempt);
                    // Equal jitter remains effective even after reaching the backoff cap.
                    let half = delay.as_millis() as u64 / 2;
                    self.idle(Duration::from_millis(half + rand::random::<u64>() % (half + 1)));
                }
            }
        }
        self.core.retire();
    }

    /// Runs one transport until it fails, needs a token, or shutdown is requested.
    fn session(&mut self, transport: &mut dyn FrameTransport) -> Outcome {
        let open_actions = self.core.on_open(Instant::now());
        let outcome = match self.execute(transport, open_actions) {
            Some(outcome) => outcome,
            None => self.pump(transport),
        };
        self.core.retire();
        self.emit(GatewayEvent::Status(ConnectionStatus::Disconnected));
        outcome
    }

    fn pump(&mut self, transport: &mut dyn FrameTransport) -> Outcome {
        loop {
            let wall = std::time::SystemTime::now();
            let suspended = wall
                .duration_since(self.last_poll_wall)
                .is_ok_and(|elapsed| elapsed > Duration::from_secs(5));
            self.last_poll_wall = wall;
            if suspended {
                let probe = self.core.probe(Instant::now()).into_iter().collect();
                if let Some(outcome) = self.execute(transport, probe) {
                    return outcome;
                }
            }
            if self.overloaded {
                self.overloaded = false;
                return Outcome::Reconnect("Gateway consumer queue full; rebuilding snapshot".into());
            }
            if self.stopping() {
                return Outcome::Shutdown;
            }
            self.check_network();
            if !self.network_available {
                return Outcome::Reconnect("Network offline".into());
            }
            while let Ok(command) = self.commands.try_recv() {
                if let Some(outcome) = self.control(&command) {
                    return outcome;
                }
                let actions = self.core.handle_command(command);
                if let Some(outcome) = self.execute(transport, actions) {
                    return outcome;
                }
            }

            let mut actions = Vec::new();
            let received = transport.recv_text();
            let idle_poll = matches!(received, Ok(None));
            match received {
                Ok(Some(text)) => match parse_frame(&text) {
                    Ok(frame) => actions.extend(self.core.handle_frame(&frame, Instant::now())),
                    Err(err) => self.emit(GatewayEvent::Diagnostic(format!("dropped frame: {err}"))),
                },
                Ok(None) => {}
                Err(err) => {
                    let code = transport.close_code();
                    actions.extend(self.core.on_transport_closed(code, &err));
                }
            }
            actions.extend(self.core.tick(Instant::now()));
            if let Some(outcome) = self.execute(transport, actions) {
                return outcome;
            }
            if idle_poll {
                std::thread::sleep(IDLE_POLL);
            }
        }
    }

    fn execute(&mut self, transport: &mut dyn FrameTransport, actions: Vec<Action>) -> Option<Outcome> {
        for action in actions {
            match action {
                Action::Send(payload) => {
                    if let Err(err) = transport.send_text(&payload.to_string()) {
                        return Some(Outcome::Reconnect(format!("send failed: {err}")));
                    }
                }
                Action::Emit(event) => self.emit(event),
                Action::Reconnect(reason) => return Some(Outcome::Reconnect(reason)),
                Action::NeedToken => return Some(Outcome::NeedToken),
                Action::Stop(reason) => return Some(Outcome::Stop(reason)),
            }
        }
        None
    }

    /// Applies commands while no transport is open. Such commands cannot produce sends.
    fn drain_idle_commands(&mut self) -> bool {
        let mut reconnect = false;
        while let Ok(command) = self.commands.try_recv() {
            reconnect |= matches!(
                command,
                Command::Reconnect | Command::FreshSnapshot | Command::Probe | Command::SetOnline(true)
            );
            let _ = self.control(&command);
            let _ = self.core.handle_command(command);
        }
        reconnect
    }

    fn control(&mut self, command: &Command) -> Option<Outcome> {
        match command {
            Command::UpdateToken(token, revision)
                if *revision >= self.core.token_revision && !token.trim().is_empty() =>
            {
                self.token_retry_at = None;
                self.token_failures = 0;
                self.token_announced = false;
            }
            Command::TokenRefreshFailed { revision, permanent }
                if *revision == self.core.token_revision && self.core.token.is_none() =>
            {
                if *permanent {
                    self.terminal = true;
                    self.emit(GatewayEvent::Error("Authentication session expired".into()));
                    return Some(Outcome::Shutdown);
                }
                self.token_failures = self.token_failures.saturating_add(1);
                self.token_retry_at = Some(Instant::now() + backoff_delay(self.token_failures));
            }
            Command::SetOnline(online) => {
                self.online = *online;
                if !online {
                    return Some(Outcome::Reconnect("Network offline".into()));
                }
            }
            _ => {}
        }
        None
    }

    /// Sleeps for `duration` while still applying commands and honoring shutdown.
    fn idle(&mut self, duration: Duration) {
        let deadline = Instant::now() + duration;
        while !self.stopping() {
            if self.check_network() {
                break;
            }
            if self.drain_idle_commands() {
                break;
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            std::thread::sleep((deadline - now).min(IDLE_POLL));
        }
    }

    fn check_network(&mut self) -> bool {
        let now = Instant::now();
        if now < self.network_check_at {
            return false;
        }
        self.network_check_at = now + Duration::from_secs(2);
        let was_online = self.network_available;
        self.network_available = transport::network_online(&self.url);
        !was_online && self.network_available
    }
}

// ---------------------------------------------------------------------------
// Public handle
// ---------------------------------------------------------------------------

pub struct Gateway {
    commands: Sender<Command>,
    events: Mutex<Option<Receiver<GatewayEvent>>>,
    shutdown: Arc<AtomicBool>,
    owners: Arc<Mutex<BTreeMap<String, usize>>>,
}

#[cfg(test)]
impl Gateway {
    pub(crate) fn with_test_commands() -> (Self, Receiver<Command>) {
        let (commands, receiver) = mpsc::channel();
        let gateway = Self {
            commands,
            events: Mutex::new(None),
            shutdown: Arc::new(AtomicBool::new(false)),
            owners: Arc::new(Mutex::new(BTreeMap::new())),
        };
        (gateway, receiver)
    }
}

/// A reader owns a subscription until this value is dropped. Two readers of the
/// same channel share the wire intent; releasing either cannot silence the other.
pub struct SubscriptionLease {
    owners: Arc<Mutex<BTreeMap<String, usize>>>,
    commands: Sender<Command>,
    key: String,
    event_type: String,
    data: Value,
}
impl Drop for SubscriptionLease {
    fn drop(&mut self) {
        let Ok(mut owners) = self.owners.lock() else {
            return;
        };
        let Some(count) = owners.get_mut(&self.key) else {
            return;
        };
        *count -= 1;
        if *count == 0 {
            owners.remove(&self.key);
            let _ = self.commands.send(Command::Dispatch {
                t: self.event_type.replace("_SUBSCRIBE", "_UNSUBSCRIBE"),
                d: self.data.clone(),
            });
        }
    }
}

impl Gateway {
    /// Starts the gateway thread for `url` (an `http(s)` or `ws(s)` gateway URL).
    #[cfg(test)]
    fn connect(url: String, token: String) -> Gateway {
        Gateway::connect_versioned(url, token, 0)
    }

    pub(crate) fn connect_versioned(url: String, token: String, revision: u64) -> Gateway {
        Gateway::start(url, Some(token), default_transport_factory(), revision)
    }

    fn start(url: String, token: Option<String>, factory: TransportFactory, revision: u64) -> Gateway {
        let (event_tx, event_rx) = mpsc::sync_channel(1024);
        let (command_tx, command_rx) = mpsc::channel();
        let shutdown = Arc::new(AtomicBool::new(false));
        let mut core = Core::new(token);
        core.token_revision = revision;
        let runner = Runner {
            url,
            factory,
            events: event_tx,
            commands: command_rx,
            shutdown: Arc::clone(&shutdown),
            core,
            token_announced: false,
            token_retry_at: None,
            token_failures: 0,
            online: true,
            terminal: false,
            network_available: true,
            network_check_at: Instant::now(),
            overloaded: false,
            last_poll_wall: std::time::SystemTime::now(),
        };
        let event_error = runner.events.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("jubbio-gateway".to_string())
            .spawn(move || runner.run())
        {
            let _ = event_error.send(GatewayEvent::Error(error.to_string()));
        }
        Gateway {
            commands: command_tx,
            events: Mutex::new(Some(event_rx)),
            shutdown,
            owners: Arc::new(Mutex::new(BTreeMap::new())),
        }
    }

    /// Takes the event receiver. The first call returns the live receiver. Later calls return
    /// a receiver that is already disconnected, because a `Receiver` cannot be cloned.
    pub fn events(&self) -> Receiver<GatewayEvent> {
        let taken = self.events.lock().ok().and_then(|mut slot| slot.take());
        taken.unwrap_or_else(|| {
            let (_tx, rx) = mpsc::channel();
            rx
        })
    }

    /// Supplies a fresh token. Used after `GatewayEvent::TokenRequired`.
    pub fn update_token(&self, token: String, revision: u64) {
        let _ = self.commands.send(Command::UpdateToken(token, revision));
    }

    pub fn token_refresh_failed(&self, revision: u64, permanent: bool) {
        let _ = self.commands.send(Command::TokenRefreshFailed { revision, permanent });
    }
    pub fn set_online(&self, online: bool) {
        let _ = self.commands.send(Command::SetOnline(online));
    }

    pub fn probe(&self) {
        let _ = self.commands.send(Command::Probe);
    }

    pub fn retry(&self) {
        let _ = self.commands.send(Command::Reconnect);
    }
    pub fn fresh_snapshot(&self) {
        let _ = self.commands.send(Command::FreshSnapshot);
    }

    /// Sets the user's presence (`online`, `idle`, `dnd`, `invisible`). Re-sent after every READY.
    pub fn set_presence(&self, state: &str, activities: Option<Value>) {
        let _ = self.commands.send(Command::SetPresence {
            state: state.to_string(),
            activities,
        });
    }

    /// Sends a dispatch such as `typing_start` or `GUILD_PRESENCE_SUBSCRIBE`, mirroring web `SEND`.
    pub fn send_dispatch(&self, event_type: &str, data: Value) {
        let _ = self.commands.send(Command::Dispatch {
            t: event_type.to_string(),
            d: data,
        });
    }

    /// Sends a raw opcode frame `{op, d}` (no dispatch `t`). Web uses this for voice join/leave
    /// via `OP_VOICE_STATE_UPDATE` (op 4), e.g. `send_raw_op(4, {guild_id, channel_id, self_mute,
    /// self_deaf})`. Delivered only while the session is ready; dropped otherwise.
    pub fn send_raw_op(&self, op: i64, data: Value) {
        let _ = self.commands.send(Command::Raw { op, d: data });
    }

    pub fn subscribe(&self, event_type: &str, mut data: Value) -> Result<SubscriptionLease, String> {
        if self.shutdown.load(Ordering::Acquire) {
            return Err("Gateway stopped".into());
        }
        let Some((kind, false)) = subscription_kind(event_type) else {
            return Err("Expected a subscribe command".into());
        };
        let required: &[&str] = match kind.as_str() {
            "GUILD_PRESENCE" => &["guild_id"],
            "CHANNEL_PRESENCE" => &["guild_id", "channel_id"],
            _ => &["channel_id"],
        };
        if required.iter().any(|key| str_field(&data, key).is_none()) {
            return Err("Subscription identity is missing".into());
        }
        for field in ["guild_id", "channel_id"] {
            if let Some(value) = str_field(&data, field) {
                data[field] = json!(value);
            }
        }
        let key = serde_json::to_string(&[
            kind,
            str_field(&data, "guild_id").unwrap_or_default(),
            str_field(&data, "channel_id").unwrap_or_default(),
        ])
        .map_err(|_| "Invalid subscription")?;
        let mut owners = self.owners.lock().map_err(|_| "Subscription registry unavailable")?;
        let count = owners.entry(key.clone()).or_default();
        if *count == 0 {
            self.commands
                .send(Command::Dispatch {
                    t: event_type.into(),
                    d: data.clone(),
                })
                .map_err(|_| "Gateway stopped")?;
        }
        *count += 1;
        Ok(SubscriptionLease {
            owners: self.owners.clone(),
            commands: self.commands.clone(),
            key,
            event_type: event_type.into(),
            data,
        })
    }

    /// Requests shutdown. The runner exits when its current socket operation returns.
    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.shutdown();
    }
}

// ---------------------------------------------------------------------------
// Tests (pure logic only; no sockets)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_readers_release_only_their_own_subscription_reference() {
        let (gateway, receiver) = Gateway::with_test_commands();
        let target = json!({"guild_id":"g","channel_id":"42"});
        let first = gateway.subscribe("CHANNEL_PRESENCE_SUBSCRIBE", target.clone()).unwrap();
        let second = gateway.subscribe("CHANNEL_PRESENCE_SUBSCRIBE", target).unwrap();
        assert!(matches!(receiver.try_recv(),Ok(Command::Dispatch{t,..}) if t=="CHANNEL_PRESENCE_SUBSCRIBE"));
        assert!(receiver.try_recv().is_err());
        drop(first);
        assert!(receiver.try_recv().is_err());
        drop(second);
        assert!(matches!(receiver.try_recv(),Ok(Command::Dispatch{t,..}) if t=="CHANNEL_PRESENCE_UNSUBSCRIBE"));
        assert!(gateway.owners.lock().unwrap().is_empty());
    }

    fn runner_fixture(capacity: usize) -> (Runner, Receiver<GatewayEvent>) {
        let (events, receiver) = mpsc::sync_channel(capacity);
        let (_, commands) = mpsc::channel();
        (
            Runner {
                url: "ws://127.0.0.1/".into(),
                factory: Box::new(|_| Err("unused test transport".into())),
                events,
                commands,
                shutdown: Arc::new(AtomicBool::new(false)),
                core: Core::new(Some("token".into())),
                token_announced: false,
                token_retry_at: None,
                token_failures: 0,
                online: true,
                terminal: false,
                network_available: true,
                network_check_at: Instant::now() + Duration::from_secs(3600),
                overloaded: false,
                last_poll_wall: std::time::SystemTime::now(),
            },
            receiver,
        )
    }
    #[test]
    fn stalled_consumer_has_bounded_queue_and_forces_authoritative_resync() {
        let (mut runner, _receiver) = runner_fixture(1);
        runner.core.session_id = Some("session".into());
        runner.core.snapshot_complete = true;
        runner.core.last_sequence = 99;
        runner.emit(GatewayEvent::Status(ConnectionStatus::Connected));
        runner.emit(GatewayEvent::Dispatch {
            event_type: "message_created".into(),
            data: json!({}),
        });
        assert!(runner.overloaded);
        assert!(runner.core.session_id.is_none());
        assert_eq!(runner.core.last_sequence, 0);
        assert!(!runner.stopping());
    }
    #[test]
    fn offline_control_and_stale_refresh_failure_do_not_remove_current_intent() {
        let (mut runner, _receiver) = runner_fixture(8);
        runner.core.handle_command(Command::Dispatch {
            t: "DM_CHANNEL_SUBSCRIBE".into(),
            d: json!({"channel_id":"42"}),
        });
        assert!(matches!(
            runner.control(&Command::SetOnline(false)),
            Some(Outcome::Reconnect(_))
        ));
        assert!(!runner.online);
        assert_eq!(runner.core.subscriptions.len(), 1);
        runner.control(&Command::SetOnline(true));
        assert!(runner.online);
        runner.core.token = None;
        runner.core.token_revision = 2;
        runner.control(&Command::TokenRefreshFailed {
            revision: 1,
            permanent: true,
        });
        assert!(!runner.terminal);
        runner.control(&Command::TokenRefreshFailed {
            revision: 2,
            permanent: false,
        });
        assert!(runner.token_retry_at.is_some());
        assert!(!runner.terminal);
        runner.control(&Command::TokenRefreshFailed {
            revision: 2,
            permanent: true,
        });
        assert!(runner.terminal);
    }

    #[test]
    fn channel_consumers_survive_guild_ack_and_unsubscribe_independently() {
        let now = Instant::now();
        let mut core = Core::new(Some("token".into()));
        for channel in ["thread", "main"] {
            core.handle_command(Command::Dispatch {
                t: "CHANNEL_PRESENCE_SUBSCRIBE".into(),
                d: json!({"guild_id":"g","channel_id":channel}),
            });
        }
        core.handle_command(Command::Dispatch {
            t: "GUILD_PRESENCE_SUBSCRIBE".into(),
            d: json!({"guild_id":"g"}),
        });
        core.on_open(now);
        core.handle_frame(&frame(r#"{"op":10,"d":{"subscription_ack":true}}"#), now);
        let actions = core.handle_frame(&frame(r#"{"op":0,"t":"READY","d":{"session_id":"s"}}"#), now);
        let sends: Vec<_> = actions
            .iter()
            .filter_map(|action| {
                if let Action::Send(value) = action {
                    Some(value)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(sends[0]["t"], "GUILD_PRESENCE_SUBSCRIBE");
        let request = sends[0]["d"]["request_id"].clone();
        let ack=parse_frame_value(json!({"op":0,"t":"SUBSCRIPTION_ACK","d":{"subscription":"GUILD_PRESENCE","request_id":request,"accepted":true}})).unwrap();
        let actions = core.handle_frame(&ack, now);
        assert_eq!(
            actions
                .iter()
                .filter(|action| matches!(action,Action::Send(value) if value["t"]=="CHANNEL_PRESENCE_SUBSCRIBE"))
                .count(),
            2
        );
        core.handle_command(Command::Dispatch {
            t: "CHANNEL_PRESENCE_UNSUBSCRIBE".into(),
            d: json!({"guild_id":"g","channel_id":"thread"}),
        });
        assert_eq!(core.subscriptions.len(), 2);
        assert!(core.subscriptions.values().any(|entry| entry.d["channel_id"] == "main"));
        let main = core
            .subscriptions
            .values()
            .find(|entry| entry.d["channel_id"] == "main")
            .unwrap()
            .request_id
            .clone()
            .unwrap();
        let ack=parse_frame_value(json!({"op":0,"t":"SUBSCRIPTION_ACK","d":{"subscription":"CHANNEL_PRESENCE","request_id":main,"accepted":true}})).unwrap();
        assert!(matches!(
            core.handle_frame(&ack, now).as_slice(),
            [Action::Emit(GatewayEvent::SubscriptionAck(SubscriptionAck {
                accepted: true,
                ..
            }))]
        ));
    }

    #[test]
    fn transient_refresh_failure_requests_a_new_token_again() {
        struct Script {
            frames: std::collections::VecDeque<String>,
        }
        impl FrameTransport for Script {
            fn send_text(&mut self, _: &str) -> Result<(), String> {
                Ok(())
            }
            fn recv_text(&mut self) -> Result<Option<String>, String> {
                Ok(self.frames.pop_front())
            }
        }
        let attempts = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = attempts.clone();
        let factory: TransportFactory = Box::new(move |_| {
            let first = counted.fetch_add(1, Ordering::SeqCst) == 0;
            let frames = if first {
                vec![json!({"op":10,"d":{}}), json!({"op":9,"d":{"message":"Invalid token"}})]
            } else {
                vec![
                    json!({"op":10,"d":{}}),
                    json!({"op":0,"t":"READY","d":{"session_id":"restored"}}),
                ]
            };
            Ok(Box::new(Script {
                frames: frames.into_iter().map(|v| v.to_string()).collect(),
            }))
        });
        let gateway = Gateway::start("ws://127.0.0.1/".into(), Some("old".into()), factory, 0);
        let events = gateway.events();
        let mut requests = 0;
        loop {
            match events.recv_timeout(Duration::from_secs(5)).unwrap() {
                GatewayEvent::TokenRequired(revision) => {
                    requests += 1;
                    if requests == 1 {
                        gateway.token_refresh_failed(revision, false);
                    } else {
                        gateway.update_token("fresh".into(), 1);
                    }
                }
                GatewayEvent::Session { session_id, .. } => {
                    assert_eq!(session_id, "restored");
                    break;
                }
                GatewayEvent::Error(error) => panic!("transient failure became terminal: {error}"),
                _ => {}
            }
        }
        assert_eq!(requests, 2);
        assert_eq!(attempts.load(Ordering::SeqCst), 2);
        gateway.shutdown();
    }

    #[test]
    fn stale_token_updates_and_status_changes_preserve_new_credentials_and_activities() {
        let mut core = Core::new(Some("initial".into()));
        core.handle_command(Command::UpdateToken("new".into(), 2));
        core.handle_command(Command::UpdateToken("old".into(), 1));
        assert_eq!(core.token.as_deref(), Some("new"));
        core.handle_command(Command::SetPresence {
            state: "online".into(),
            activities: Some(json!([{"name":"Game","type":0}])),
        });
        core.handle_command(Command::SetPresence {
            state: "dnd".into(),
            activities: None,
        });
        assert_eq!(core.presence.as_ref().unwrap().1.as_ref().unwrap()[0]["name"], "Game");
    }

    #[test]
    fn stale_gateway_rejection_keeps_the_rotated_token() {
        let mut core = Core::new(Some("old-token".into()));
        core.on_open(Instant::now());
        core.handle_command(Command::UpdateToken("new-token".into(), 1));
        let actions = core.on_transport_closed(Some(4004), "expired");
        assert!(matches!(actions.as_slice(), [Action::Reconnect(_)]));
        assert_eq!(core.token.as_deref(), Some("new-token"));

        core.on_open(Instant::now());
        let actions = core.on_transport_closed(Some(4004), "expired");
        assert!(matches!(actions.as_slice(), [Action::NeedToken]));
        assert!(core.token.is_none());
    }

    #[test]
    fn messagepack_connection_hydrates_snapshot_and_resumes() {
        use std::net::{TcpListener, TcpStream};
        use tungstenite::{accept, Message, WebSocket};

        fn send(socket: &mut WebSocket<TcpStream>, data: Value) {
            socket
                .send(Message::Binary(rmp_serde::to_vec(&data).unwrap().into()))
                .unwrap();
        }

        fn read(socket: &mut WebSocket<TcpStream>) -> Value {
            let Message::Binary(bytes) = socket.read().unwrap() else {
                panic!("expected binary MessagePack");
            };
            rmp_serde::from_slice(&bytes).unwrap()
        }

        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = gateway_url(&format!("ws://{}/", listener.local_addr().unwrap()), GATEWAY_ENCODING).unwrap();
        let server = std::thread::spawn(move || {
            let stream = listener.accept().unwrap().0;
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut socket = accept(stream).unwrap();
            send(&mut socket, json!({"op":10,"d":{"heartbeat_interval":45000}}));
            let identify = read(&mut socket);
            assert_eq!(identify["op"], OP_IDENTIFY);
            assert_eq!(identify["d"]["ready_supplemental_version"], 2);
            send(
                &mut socket,
                json!({"op":0,"s":"10","t":"READY","d":{"session_id":"mock-session","ready_supplemental_version":2}}),
            );
            send(
                &mut socket,
                json!({"op":0,"s":"12","t":"message_created","d":{
                    "id": 9007199254740993u64, "channel_id": "7", "content": "live"
                }}),
            );
            assert_eq!(
                read(&mut socket),
                json!({"op": 0, "t": "NOTIFICATION_ACK", "d": {
                    "channel_id": "7", "message_id": "9007199254740993",
                }})
            );
            send(
                &mut socket,
                json!({"op":0,"t":"READY_SUPPLEMENTAL","d":{
                    "ready_supplemental_version": 2, "snapshot_id": "mock", "snapshot_sequence": "10",
                    "pending_events": SNAPSHOT_PARTS, "private_channels": [{"id": "7"}]
                }}),
            );
            for kind in [
                "READY_DM_PREVIEWS",
                "READY_SUPPLEMENTAL_COMPLETE",
                "READY_PRESENCES",
                "READY_VOICE_STATES",
            ] {
                send(
                    &mut socket,
                    json!({"op":0,"t":kind,"d":{
                        "ready_supplemental_version": 2, "snapshot_id": "mock", "snapshot_sequence": 10,
                        "status": "ok", "private_channels": [{"id":"7","last_message":{"id":"11","content":"snapshot"}}]
                    }}),
                );
            }
            send(&mut socket, json!({"op":7,"d":{}}));
            let stream = listener.accept().unwrap().0;
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut socket = accept(stream).unwrap();
            send(&mut socket, json!({"op":10,"d":{}}));
            let resume = read(&mut socket);
            assert_eq!(resume["op"], OP_RESUME);
            assert_eq!(resume["d"]["last_sequence"], 12);
            assert_eq!(resume["d"]["ready_snapshot_complete"], true);
            send(
                &mut socket,
                json!({"op":0,"s":12,"t":"RESUMED","d":{
                    "session_id":"mock-session","ready_supplemental_version":2
                }}),
            );
        });
        let gateway = Gateway::connect(url, "test-token".into());
        let events = gateway.events();
        let mut preview_received = false;
        let mut live_received = false;
        loop {
            match events.recv_timeout(Duration::from_secs(7)).unwrap() {
                GatewayEvent::SnapshotReady { parts, .. } => {
                    preview_received = parts.contains_key("READY_DM_PREVIEWS");
                }
                GatewayEvent::MessageCreated(message) => {
                    assert!(preview_received);
                    assert_eq!(message.message_id, "9007199254740993");
                    live_received = true;
                }
                GatewayEvent::Session { event_type, .. } if event_type == "RESUMED" => break,
                _ => {}
            }
        }
        assert!(live_received);
        gateway.shutdown();
        server.join().unwrap();
    }

    #[test]
    fn incomplete_snapshot_is_never_published_and_cannot_resume() {
        let now = Instant::now();
        let mut core = Core::new(Some("test-token".into()));
        core.on_open(now);
        core.handle_frame(&frame(r#"{"op":10,"d":{}}"#), now);
        core.handle_frame(
            &frame(r#"{"op":0,"t":"READY","s":1,"d":{"session_id":"s","ready_supplemental_version":2}}"#),
            now,
        );
        let actions = core.handle_frame(
            &frame(
                r#"{"op":0,"t":"READY_SUPPLEMENTAL","d":{
            "ready_supplemental_version":2,"snapshot_id":"a","snapshot_sequence":1,
            "pending_events":["READY_PRESENCES","READY_VOICE_STATES","READY_DM_PREVIEWS"],"guilds":[]
        }}"#,
            ),
            now,
        );
        assert!(actions.is_empty());
        let wrong = core.handle_frame(
            &frame(
                r#"{"op":0,"t":"READY_PRESENCES","d":{
            "ready_supplemental_version":2,"snapshot_id":"old","snapshot_sequence":1,"status":"ok"
        }}"#,
            ),
            now,
        );
        assert!(wrong.is_empty());
        assert!(matches!(
            core.tick(now + Duration::from_secs(30)).as_slice(),
            [Action::Reconnect(_)]
        ));
        core.retire();
        assert!(core.session_id.is_none());
    }

    #[test]
    fn subscription_ack_timeout_probes_and_replays_intent() {
        let now = Instant::now();
        let mut core = Core::new(Some("test-token".into()));
        core.on_open(now);
        core.handle_frame(&frame(r#"{"op":10,"d":{"subscription_ack":true}}"#), now);
        core.handle_frame(&frame(r#"{"op":0,"t":"READY","d":{"session_id":"s"}}"#), now);
        core.on_outgoing("DM_CHANNEL_SUBSCRIBE".into(), json!({"channel_id":"7"}), now);
        let actions = core.tick(now + HANDSHAKE_TIMEOUT);
        assert!(actions
            .iter()
            .any(|action| matches!(action, Action::Send(value) if value["op"] == OP_HEARTBEAT)));
        assert!(actions
            .iter()
            .any(|action| matches!(action, Action::Send(value) if value["d"]["request_id"] == "2")));
        core.handle_frame(&frame(r#"{"op":11}"#), now + HANDSHAKE_TIMEOUT);
        core.handle_frame(
            &frame(
                r#"{"op":0,"t":"SUBSCRIPTION_ACK","d":{
            "subscription":"DM_CHANNEL","request_id":"2","accepted":true
        }}"#,
            ),
            now + HANDSHAKE_TIMEOUT,
        );
        assert!(core.tick(now + HANDSHAKE_TIMEOUT * 3).is_empty());
    }

    #[test]
    fn unreplayed_gap_requests_a_fresh_socket_snapshot() {
        let now = Instant::now();
        let mut core = Core::new(Some("test-token".into()));
        core.on_open(now);
        core.handle_frame(&frame(r#"{"op":10,"d":{}}"#), now);
        core.handle_frame(&frame(r#"{"op":0,"s":7,"t":"READY","d":{"session_id":"s"}}"#), now);
        core.retire();
        core.on_open(now);
        core.handle_frame(&frame(r#"{"op":10,"d":{}}"#), now);
        assert!(core
            .handle_frame(
                &frame(r#"{"op":0,"s":8,"t":"friend_removed","d":{"user_id":"9"}}"#),
                now
            )
            .is_empty());
        assert_eq!(core.last_sequence, 7);
        let result = core.handle_frame(
            &frame(
                r#"{"op":0,"s":10,"t":"RESUMED","d":{
            "session_id":"s","sequence_gap":{"has_gap":true},"missed_events":2
        }}"#,
            ),
            now,
        );
        assert!(matches!(result.as_slice(), [Action::Reconnect(_)]));
        assert!(core.session_id.is_none());
        core.retire();
        core.on_open(now);
        let result = core.handle_frame(&frame(r#"{"op":10,"d":{}}"#), now);
        assert!(matches!(result.as_slice(), [Action::Send(value)] if value["op"] == OP_IDENTIFY));
    }

    fn frame(text: &str) -> Frame {
        parse_frame(text).expect("valid frame")
    }

    #[test]
    fn backoff_doubles_and_caps_at_30s() {
        let secs: Vec<u64> = (1..=7).map(|n| backoff_delay(n).as_secs()).collect();
        assert_eq!(secs, vec![1, 2, 4, 8, 16, 30, 30]);
        assert_eq!(backoff_delay(0), Duration::from_secs(1));
        assert_eq!(backoff_delay(u32::MAX), Duration::from_secs(30));
    }

    #[test]
    fn heartbeat_times_out_after_three_intervals() {
        let base = Instant::now();
        let interval = Duration::from_millis(1000);
        assert!(!heartbeat_timed_out(None, base, interval));
        assert!(!heartbeat_timed_out(
            Some(base),
            base + Duration::from_millis(2999),
            interval
        ));
        assert!(heartbeat_timed_out(
            Some(base),
            base + Duration::from_millis(3000),
            interval
        ));
    }

    #[test]
    fn identify_payload_shape() {
        let p = identify_payload("tok");
        assert_eq!(p["op"], 2);
        assert_eq!(p["d"]["token"], "tok");
        assert_eq!(p["d"]["ready_supplemental_version"], 2);
    }

    #[test]
    fn close_codes_map_to_policy() {
        assert_eq!(close_action(Some(4003)), CloseAction::RefreshToken);
        assert_eq!(close_action(Some(1008)), CloseAction::Terminal);
        assert_eq!(close_action(Some(4006)), CloseAction::ClearSession);
        assert_eq!(close_action(Some(1006)), CloseAction::Retry);
        assert_eq!(close_action(None), CloseAction::Retry);
    }

    #[test]
    fn gateway_url_rewrites_scheme_and_adds_encoding() {
        assert_eq!(
            gateway_url("https://realtime.jubbio.com/", "msgpack").unwrap(),
            "wss://realtime.jubbio.com/?encoding=msgpack"
        );
        assert_eq!(
            gateway_url("ws://localhost:5003/?x=1", "msgpack").unwrap(),
            "ws://localhost:5003/?x=1&encoding=msgpack"
        );
        assert!(gateway_url("ftp://nope", "msgpack").is_err());
        assert_eq!(
            gateway_url("wss://realtime.jubbio.com/?encoding=json&x=1", "msgpack").unwrap(),
            "wss://realtime.jubbio.com/?x=1&encoding=msgpack"
        );
        assert!(gateway_url("wss://user:secret@realtime.jubbio.com/", "msgpack").is_err());
    }

    #[test]
    fn nested_dispatch_is_unwrapped_and_parsed() {
        let f = frame(
            r#"{"op":0,"s":5,"d":{"type":"message_created","data":{"channel_id":123,"id":"9","content":"hi","author":{"id":7}}}}"#,
        );
        let (event_type, data) = dispatch_of(&f).expect("dispatch");
        assert_eq!(event_type, "message_created");
        match parse_event(&event_type, data) {
            GatewayEvent::MessageCreated(m) => {
                assert_eq!(m.channel_id, "123");
                assert_eq!(m.message_id, "9");
                assert_eq!(m.content, "hi");
                assert_eq!(m.author_id.as_deref(), Some("7"));
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn unknown_or_malformed_dispatch_falls_back_to_generic() {
        let event = parse_event("message_deleted", serde_json::json!({"id": "1"}));
        assert!(matches!(event, GatewayEvent::Dispatch { ref event_type, .. } if event_type == "message_deleted"));
    }

    #[test]
    fn subscription_kinds_are_recognized() {
        assert_eq!(
            subscription_kind("GUILD_PRESENCE_SUBSCRIBE"),
            Some(("GUILD_PRESENCE".to_string(), false))
        );
        assert_eq!(
            subscription_kind("DM_CHANNEL_UNSUBSCRIBE"),
            Some(("DM_CHANNEL".to_string(), true))
        );
        assert_eq!(subscription_kind("OTHER_SUBSCRIBE"), None);
        assert_eq!(subscription_kind("typing_start"), None);
    }

    #[test]
    fn handshake_identify_then_ready_then_heartbeat() {
        let t0 = Instant::now();
        let mut core = Core::new(Some("tok".to_string()));
        core.on_open(t0);

        let hello = frame(r#"{"op":10,"d":{"heartbeat_interval":1000,"subscription_ack":true}}"#);
        let actions = core.handle_frame(&hello, t0);
        assert_eq!(actions.len(), 1);
        assert!(matches!(&actions[0], Action::Send(v) if v["op"] == 2));

        // Presence set before READY is re-sent once the session is ready.
        assert!(core
            .handle_command(Command::SetPresence {
                state: "dnd".into(),
                activities: None
            })
            .is_empty());

        let ready = frame(r#"{"op":0,"t":"READY","s":1,"d":{"session_id":"s1"}}"#);
        let actions = core.handle_frame(&ready, t0 + Duration::from_millis(10));
        assert_eq!(core.phase, Phase::Ready);
        assert_eq!(core.session_id.as_deref(), Some("s1"));
        assert_eq!(core.last_sequence, 1);
        assert!(actions.contains(&Action::Emit(GatewayEvent::Status(ConnectionStatus::Connected))));
        assert!(actions
            .iter()
            .any(|a| matches!(a, Action::Send(v) if v["t"] == "update_status")));

        // The first heartbeat is due one interval after HELLO and carries the last sequence.
        assert!(core.tick(t0 + Duration::from_millis(500)).is_empty());
        let beat = core.tick(t0 + Duration::from_millis(1000));
        assert_eq!(beat, vec![Action::Send(heartbeat_payload(1))]);
    }

    #[test]
    fn handshake_timeout_requests_reconnect() {
        let t0 = Instant::now();
        let mut core = Core::new(Some("tok".to_string()));
        core.on_open(t0);
        assert!(core.tick(t0 + Duration::from_millis(9_999)).is_empty());
        assert_eq!(
            core.tick(t0 + HANDSHAKE_TIMEOUT),
            vec![Action::Reconnect("Handshake timeout".to_string())]
        );
    }

    #[test]
    fn missing_token_asks_for_token_instead_of_identifying() {
        let t0 = Instant::now();
        let mut core = Core::new(None);
        core.on_open(t0);
        let hello = frame(r#"{"op":10,"d":{"heartbeat_interval":1000}}"#);
        assert_eq!(core.handle_frame(&hello, t0), vec![Action::NeedToken]);
    }

    #[test]
    fn subscriptions_are_replayed_with_fresh_request_ids() {
        let t0 = Instant::now();
        let mut core = Core::new(Some("tok".to_string()));
        core.on_open(t0);
        core.handle_frame(&frame(r#"{"op":10,"d":{"heartbeat_interval":1000}}"#), t0);
        core.handle_frame(&frame(r#"{"op":0,"t":"READY","s":1,"d":{"session_id":"s1"}}"#), t0);

        let sub = Command::Dispatch {
            t: "GUILD_PRESENCE_SUBSCRIBE".to_string(),
            d: serde_json::json!({"guild_id": "g1"}),
        };
        let actions = core.handle_command(sub);
        assert_eq!(actions.len(), 1);
        let Action::Send(payload) = &actions[0] else {
            panic!("expected send")
        };
        assert_eq!(payload["d"]["request_id"], "1");

        // Dropping the transport and resuming replays the subscription with a new request id.
        core.retire();
        core.on_open(t0);
        let hello = frame(r#"{"op":10,"d":{"heartbeat_interval":1000}}"#);
        core.handle_frame(&hello, t0);
        let actions = core.handle_frame(&frame(r#"{"op":0,"t":"RESUMED","s":2,"d":{"session_id":"s1"}}"#), t0);
        assert!(actions
            .iter()
            .any(|a| matches!(a, Action::Send(v) if v["d"]["request_id"] == "2")));

        // The matching ACK is surfaced to the caller.
        let ack = frame(
            r#"{"op":0,"t":"SUBSCRIPTION_ACK","d":{"subscription":"GUILD_PRESENCE","request_id":"2","accepted":true}}"#,
        );
        let actions = core.handle_frame(&ack, t0);
        assert!(matches!(&actions[0], Action::Emit(GatewayEvent::SubscriptionAck(a)) if a.accepted));
    }

    #[test]
    fn invalid_session_with_token_text_requests_token() {
        let t0 = Instant::now();
        let mut core = Core::new(Some("tok".to_string()));
        core.on_open(t0);
        let f = frame(r#"{"op":9,"d":{"message":"Invalid token"}}"#);
        assert_eq!(core.handle_frame(&f, t0), vec![Action::NeedToken]);
        assert!(core.token.is_none());
    }

    #[test]
    fn backoff_resets_only_after_a_stable_ready() {
        let t0 = Instant::now();
        let mut core = Core::new(Some("tok".to_string()));
        assert_eq!(core.schedule_retry(), 1);
        assert_eq!(core.schedule_retry(), 2);
        core.on_open(t0);
        core.handle_frame(&frame(r#"{"op":10,"d":{"heartbeat_interval":1000}}"#), t0);
        core.handle_frame(&frame(r#"{"op":0,"t":"READY","s":1,"d":{"session_id":"s1"}}"#), t0);
        // A HEARTBEAT_ACK shortly after READY keeps the backoff counter.
        core.handle_frame(&frame(r#"{"op":11}"#), t0 + Duration::from_millis(100));
        assert_eq!(core.retry_count, 2);
        // An ACK after two intervals of stable READY resets it.
        core.handle_frame(&frame(r#"{"op":11}"#), t0 + Duration::from_millis(2_000));
        assert_eq!(core.retry_count, 0);
    }

    #[test]
    fn the_websocket_log_line_has_the_prefix_the_source_and_cuts_a_long_payload() {
        let line = ws_line("gateway", "{\"op\":11}");
        assert_eq!(line, "WS: [gateway] {\"op\":11}");
        let long = ws_line("gateway", &"x".repeat(2000));
        assert!(long.starts_with("WS: [gateway] x") && long.ends_with('…'));
        assert!(long.chars().count() < 1230);
    }
}
