//! A short-lived pen on one LiveKit screenshare. Wire layout is shared with
//! src/services/voice/screenPen.ts. No desktop pixels or input events are sent.
use serde::Deserialize;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

pub(super) const TOPIC: &str = "jubbio.pen.v1";
pub(super) const ATTRIBUTE: &str = "jubbio.draw.v1";
pub(super) const MAX_POINTS: usize = 24;
pub(super) const TTL: Duration = Duration::from_millis(3200);
const HEADER: usize = 36;
pub(super) type Point = [u16; 2];
pub(super) type Ink = Arc<VecDeque<Chunk>>;

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub(super) enum Mode {
    Room,
    Allow,
    Off,
}

impl Mode {
    pub(super) fn action(self) -> &'static str {
        match self {
            Self::Room => "room",
            Self::Allow => "allow",
            Self::Off => "off",
        }
    }
    pub(super) fn allows(self, room: bool) -> bool {
        self == Self::Allow || self == Self::Room && room
    }
}

#[derive(Clone, PartialEq, Eq, Deserialize)]
pub(super) struct Policy {
    pub sid: String,
    pub track: String,
    pub key: String,
    pub mode: Mode,
}

#[derive(Deserialize)]
pub(super) struct Lease {
    pub sid: String,
    pub key: String,
    pub token: String,
    pub until: i64,
}

fn key(s: &str) -> bool {
    s.len() == 32
        && s.bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
}

impl Policy {
    pub(super) fn valid(&self, sid: &str, track: &str) -> bool {
        !sid.is_empty()
            && !track.is_empty()
            && self.sid == sid
            && self.track == track
            && key(&self.key)
    }
}

impl Lease {
    pub(super) fn valid(&self, sid: &str, policy: &Policy, now: i64) -> bool {
        self.sid == sid
            && !sid.is_empty()
            && self.key == policy.key
            && key(&self.token)
            && self.until > now
            && self.until <= now.saturating_add(9000)
    }
}

#[derive(Clone)]
pub(super) struct Chunk {
    pub time: Instant,
    pub points: Arc<[Point]>,
}

impl Chunk {
    pub fn opacity(&self) -> f32 {
        (TTL.saturating_sub(self.time.elapsed()).as_secs_f32() / 0.6).min(1.0)
    }
}

pub(super) fn push(ink: &mut Ink, points: Vec<Point>) {
    let chunks = Arc::make_mut(ink);
    if chunks.len() >= 288 {
        chunks.pop_front();
    }
    chunks.push_back(Chunk {
        time: Instant::now(),
        points: points.into(),
    });
}

pub(super) fn expire(ink: &mut Ink) -> bool {
    if !ink.front().is_some_and(|c| c.time.elapsed() >= TTL) {
        return false;
    }
    let chunks = Arc::make_mut(ink);
    while chunks.front().is_some_and(|c| c.time.elapsed() >= TTL) {
        chunks.pop_front();
    }
    true
}

#[derive(Clone, Default)]
pub(super) struct View {
    pub room: bool,
    pub mode: Option<Mode>,
    pub pending: bool,
    pub available: Arc<BTreeMap<String, String>>,
    pub active: Option<String>,
    pub ready: bool,
    pub incoming: Ink,
    pub outgoing: Ink,
}

pub(super) enum Command {
    Set(Mode),
    Begin { publisher: String, track: String },
    Stop,
    Draw { track: String, points: Vec<Point> },
    Blocked(std::collections::BTreeSet<String>),
}

pub(super) fn encode(token: &str, seq: u32, points: &[Point]) -> Option<Vec<u8>> {
    if !key(token) || seq == 0 || !(1..=MAX_POINTS).contains(&points.len()) {
        return None;
    }
    let mut bytes = Vec::with_capacity(HEADER + 4 * points.len());
    bytes.extend_from_slice(token.as_bytes());
    bytes.extend_from_slice(&seq.to_be_bytes());
    for p in points {
        bytes.extend_from_slice(&p[0].to_be_bytes());
        bytes.extend_from_slice(&p[1].to_be_bytes());
    }
    Some(bytes)
}

pub(super) fn valid_size(len: usize) -> bool {
    (HEADER + 4..=HEADER + MAX_POINTS * 4).contains(&len) && len % 4 == 0
}

pub(super) fn decode(data: &[u8], token: &str, previous: u32) -> Option<(u32, Vec<Point>)> {
    if !valid_size(data.len()) || !key(token) || &data[..32] != token.as_bytes() {
        return None;
    }
    let seq = u32::from_be_bytes(data[32..36].try_into().ok()?);
    if seq <= previous {
        return None;
    }
    let points = data[HEADER..]
        .chunks_exact(4)
        .map(|p| {
            [
                u16::from_be_bytes([p[0], p[1]]),
                u16::from_be_bytes([p[2], p[3]]),
            ]
        })
        .collect();
    Some((seq, points))
}

/// Pixels inside the actual contain-fit picture. Never clamp a click in a
/// black bar onto the nearest edge of the stream.
#[derive(Clone, Copy)]
pub(super) struct Picture {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
impl Picture {
    pub fn fit(x: f32, y: f32, w: f32, h: f32, video_w: f32, video_h: f32) -> Option<Self> {
        if ![w, h, video_w, video_h]
            .into_iter()
            .all(|a| a.is_finite() && a > 0.)
        {
            return None;
        }
        let ratio = (w / video_w).min(h / video_h);
        let (width, height) = (video_w * ratio, video_h * ratio);
        Some(Self {
            x: x + (w - width) / 2.,
            y: y + (h - height) / 2.,
            width,
            height,
        })
    }
    pub fn point(self, x: f32, y: f32) -> Option<Point> {
        let (u, v) = ((x - self.x) / self.width, (y - self.y) / self.height);
        if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
        Some([(u * 65535.).round() as u16, (v * 65535.).round() as u16])
    }
    pub fn pixel(self, [u, v]: Point) -> (f32, f32) {
        (
            self.x + self.width * f32::from(u) / 65535.,
            self.y + self.height * f32::from(v) / 65535.,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str = "0123456789abcdef0123456789abcdef";
    #[test]
    fn web_wire_and_replay() {
        let mut bytes = KEY.as_bytes().to_vec();
        bytes.extend([1, 2, 3, 4, 0, 0, 255, 255, 128, 0, 64, 0]);
        let points = [[0, 65535], [32768, 16384]];
        assert_eq!(encode(KEY, 0x01020304, &points).unwrap(), bytes);
        assert_eq!(decode(&bytes, KEY, 0), Some((0x01020304, points.to_vec())));
        assert!(decode(&bytes, KEY, 0x01020304).is_none());
        assert!(decode(&bytes, "abcdef0123456789abcdef0123456789", 0).is_none());
        for size in [0, 3, 32, 36, 39, 41, 133, 136, 1024] {
            assert!(!valid_size(size));
        }
    }
    #[test]
    fn same_target_in_different_viewports() {
        let a = Picture::fit(32., 32., 480., 540., 1280., 720.).unwrap();
        let b = Picture::fit(-1920., 0., 1920., 1080., 1920., 1080.).unwrap();
        assert!(a.point(100., 60.).is_none());
        let p = a.point(152., 234.5).unwrap();
        assert_eq!(p, [16384, 16384]);
        let (x, y) = b.pixel(p);
        assert!((x + 1440.).abs() < 0.02 && (y - 270.).abs() < 0.02);
        assert!(Picture::fit(0., 0., 0., 200., 800., 600.).is_none());
    }
    #[test]
    fn scope_grant_and_expiry() {
        let mut policy = Policy {
            sid: "PA_owner".into(),
            track: "TR_a".into(),
            mode: Mode::Room,
            key: KEY.into(),
        };
        assert!(policy.valid("PA_owner", "TR_a") && !policy.valid("PA_owner", "TR_b"));
        let lease = Lease {
            sid: "PA_viewer".into(),
            token: KEY.into(),
            key: KEY.into(),
            until: 9_000,
        };
        assert!(lease.valid("PA_viewer", &policy, 1_000));
        assert!(
            !lease.valid("PA_other", &policy, 1_000) && !lease.valid("PA_viewer", &policy, 9_000)
        );
        policy.key = "a".repeat(32);
        assert!(!lease.valid("PA_viewer", &policy, 1_000));
        assert!(Mode::Allow.allows(false) && Mode::Room.allows(true));
        assert!(!Mode::Off.allows(true) && !Mode::Room.allows(false));
        let mut ink = Ink::default();
        push(&mut ink, vec![[1, 1]]);
        Arc::make_mut(&mut ink)[0].time -= TTL;
        assert!(expire(&mut ink) && ink.is_empty());
    }
}
