//! Authorisation and data-channel handling live on the existing voice actor.
//! A signed-in HTTP request grants a short lease. Only LiveKit attributes set
//! by the voice service bind that lease to a connected participant and stream.
use super::super::pen::{self, Command, Lease, Mode, Policy};
use super::*;
use serde::Deserialize;
use std::{collections::BTreeSet, time::Instant};

#[derive(Deserialize)]
pub(super) struct Reply {
    now: i64,
    policy: Policy,
    lease: Option<Lease>,
}

pub(super) struct ResultEvent {
    id: u64,
    reply: Option<Reply>,
    sent: Instant,
}

struct Host {
    track: String,
    sid: String,
    policy: Option<Policy>,
    pending: Option<(u64, Option<Mode>)>,
    retry: Option<Instant>,
    attempts: u8,
}

struct Writer {
    publisher: String,
    policy: Policy,
    lease: Option<Lease>,
    pending: Option<u64>,
    renew: Instant,
    seq: u32,
}

#[derive(Default)]
struct Reader {
    token: String,
    sequence: u32,
    rate: Rate,
}

#[derive(Default)]
struct Rate {
    since: Option<Instant>,
    count: u32,
}

impl Rate {
    fn allows(&mut self, limit: u32) -> bool {
        if self
            .since
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
        {
            self.since = Some(Instant::now());
            self.count = 0;
        }
        self.count < limit
    }
}

pub(super) struct Drawing {
    room: Arc<Room>,
    session: crate::C,
    state: watch::Sender<Snapshot>,
    tx: mpsc::Sender<ResultEvent>,
    next: u64,
    clock: Option<(Instant, i64)>,
    host: Option<Host>,
    writer: Option<Writer>,
    readers: BTreeMap<String, Reader>,
    blocked: BTreeSet<String>,
    rate: Rate,
    view: pen::View,
    #[cfg(windows)]
    overlay: Option<super::super::pen_overlay::Overlay>,
}

fn parse<T: serde::de::DeserializeOwned>(raw: Option<&String>) -> Option<T> {
    serde_json::from_str(raw.filter(|s| s.len() <= 1024)?).ok()
}

fn trusted(p: &Participant, drawing: bool) -> bool {
    let Some(grant) = p.permission() else {
        return false;
    };
    if grant.can_update_metadata
        || grant.hidden
        || !grant.can_publish_data
        || drawing && !grant.can_subscribe
    {
        return false;
    }
    let metadata = p.metadata();
    metadata.is_empty()
        || serde_json::from_str::<serde_json::Value>(&metadata).is_ok_and(|m| {
            m.is_object()
                && m["server_muted"] != true
                && m["server_deaf"] != true
                && m["is_bot"] != true
        })
}

fn room_permission(room: &Room) -> bool {
    room.name().starts_with("voice_")
        && serde_json::from_str::<serde_json::Value>(&room.metadata())
            .is_ok_and(|m| m["screen_drawing"] == true)
}

impl Drawing {
    pub(super) fn new(
        room: Arc<Room>,
        config: &Config,
        state: &watch::Sender<Snapshot>,
        tx: mpsc::Sender<ResultEvent>,
    ) -> Self {
        Self {
            room,
            session: config.session.clone(),
            state: state.clone(),
            tx,
            next: 0,
            clock: None,
            host: None,
            writer: None,
            readers: Default::default(),
            blocked: Default::default(),
            rate: Default::default(),
            view: Default::default(),
            #[cfg(windows)]
            overlay: None,
        }
    }

    fn now(&self) -> i64 {
        self.clock.map_or(i64::MAX, |(t, ms)| {
            ms.saturating_add(t.elapsed().as_millis() as i64)
        })
    }

    fn request(&mut self, action: &str, publisher: &str, track: &str, key: Option<&str>) -> u64 {
        let local = self.room.local_participant();
        let mut body = serde_json::json!({"room":self.room.name(),"sid":local.sid().to_string(),
            "action":action,"publisher":publisher,"track":track});
        if let Some(key) = key {
            body["key"] = key.into();
            if let Some(active) = self.writer.as_ref().and_then(|w| w.lease.as_ref()) {
                body["renew"] = active.token.as_str().into();
            }
        }
        let session = self.session.clone();
        self.next += 1;
        let id = self.next;
        let tx = self.tx.clone();
        tokio::spawn(async move {
            let sent = Instant::now();
            let job = tokio::task::spawn_blocking(move || {
                crate::app_api::AppApi::for_session(session, 0)?.request_json::<Reply>(
                    reqwest::Method::POST,
                    "/api/v1/voice/screen-drawing",
                    &body,
                )
            });
            let reply = match tokio::time::timeout(Duration::from_secs(5), job).await {
                Ok(Ok(Ok(reply))) if reply.now > 0 => Some(reply),
                _ => None,
            };
            let _ = tx.send(ResultEvent { id, reply, sent }).await;
        });
        id
    }

    fn update(&self) {
        self.state.send_modify(|s| s.pen = self.view.clone());
    }

    fn clear(&mut self) {
        self.view.incoming = Default::default();
        #[cfg(windows)]
        if let Some(overlay) = &mut self.overlay {
            overlay.clear();
        }
    }

    fn stop(&mut self) {
        self.writer = None;
        self.view.active = None;
        self.view.ready = false;
        self.view.outgoing = Default::default();
    }

    fn policy(&mut self, mode: Option<Mode>) {
        let Some(host) = self.host.as_ref().filter(|h| h.pending.is_none()) else {
            return;
        };
        let track = host.track.clone();
        let user = self.room.local_participant().identity();
        let id = self.request(
            mode.map_or("start", Mode::action),
            user.as_str(),
            &track,
            None,
        );
        let host = self.host.as_mut().unwrap();
        host.pending = Some((id, mode));
        host.policy = None;
        host.retry = None;
        host.attempts = host.attempts.saturating_add(1);
        self.view.mode = None;
        self.view.pending = true;
        self.clear();
        self.readers.clear();
    }

    fn acquire(&mut self) {
        let Some(pen) = self.writer.as_ref().filter(|w| w.pending.is_none()) else {
            return;
        };
        let (publisher, policy) = (pen.publisher.clone(), pen.policy.clone());
        let id = self.request("pen", &publisher, &policy.track, Some(&policy.key));
        self.writer.as_mut().unwrap().pending = Some(id);
    }

    pub(super) fn complete(&mut self, result: ResultEvent) {
        let ResultEvent { id, reply, sent } = result;
        if let Some(host) = self
            .host
            .as_mut()
            .filter(|h| h.pending.is_some_and(|(n, _)| n == id))
        {
            let mode = host.pending.take().unwrap().1;
            self.view.pending = false;
            if let Some(reply) = reply.filter(|r| {
                r.policy.valid(&host.sid, &host.track) && mode.is_none_or(|m| r.policy.mode == m)
            }) {
                self.clock = Some((sent, reply.now));
                self.view.mode = Some(reply.policy.mode);
                host.policy = Some(reply.policy);
            } else if mode.is_none() && host.attempts < 4 {
                host.retry =
                    Some(Instant::now() + Duration::from_millis(600 << (host.attempts - 1)));
            } else {
                self.view.mode = Some(Mode::Off);
                if mode.is_some() {
                    self.state
                        .send_modify(|s| s.error = Some("screenPen.failed"));
                }
            }
        } else if let Some(writer) = self.writer.as_mut().filter(|w| w.pending == Some(id)) {
            let sid = self.room.local_participant().sid();
            if let Some(reply) = reply.filter(|r| {
                r.policy == writer.policy
                    && r.lease.as_ref().is_some_and(|l| {
                        writer
                            .lease
                            .as_ref()
                            .is_none_or(|previous| previous.token == l.token)
                            && l.valid(
                                sid.as_str(),
                                &r.policy,
                                r.now.saturating_add(sent.elapsed().as_millis() as i64),
                            )
                    })
            }) {
                self.clock = Some((sent, reply.now));
                writer.lease = reply.lease;
                writer.pending = None;
                writer.renew = sent + Duration::from_secs(5);
                self.view.ready = true;
            } else {
                self.stop();
                self.state
                    .send_modify(|s| s.error = Some("screenPen.failed"));
            }
        } else {
            return;
        }
        self.update();
    }

    // Fetch a trusted voice participant for the viewer, then verify the exact
    // subscribed video. A separate screen worker may own that publication.
    fn available(&self, publisher: &str) -> Option<Policy> {
        let local = self.room.local_participant();
        if self.blocked.contains(publisher)
            || self.room.connection_state() != ConnectionState::Connected
            || !trusted(&Participant::Local(local), true)
        {
            return None;
        }
        let peers = self.room.remote_participants();
        let owner = peers.get(&livekit::id::ParticipantIdentity::from(
            publisher.to_owned(),
        ))?;
        if !trusted(&Participant::Remote(owner.clone()), false) {
            return None;
        }
        let policy: Policy = parse(owner.attributes().get(pen::ATTRIBUTE))?;
        let sid = owner.sid();
        if !policy.valid(sid.as_str(), &policy.track)
            || !policy.mode.allows(room_permission(&self.room))
        {
            return None;
        }
        let worker = format!("screen:{publisher}:{sid}");
        let published = peers
            .values()
            .filter(|p| {
                let id = p.identity();
                id.as_str() == publisher || id.as_str() == worker
            })
            .any(|p| {
                p.track_publications().values().any(|t| {
                    t.sid().as_str() == policy.track
                        && t.source() == TrackSource::Screenshare
                        && !t.is_muted()
                        && t.is_subscribed()
                        && t.kind() == TrackKind::Video
                })
            });
        published.then_some(policy)
    }

    fn enabled(&self) -> Option<&Policy> {
        let host = self.host.as_ref()?;
        let policy = host.policy.as_ref()?;
        let me = self.room.local_participant();
        if self.room.connection_state() != ConnectionState::Connected
            || host.pending.is_some()
            || !policy.valid(me.sid().as_str(), &host.track)
            || !policy.mode.allows(room_permission(&self.room))
            || !trusted(&Participant::Local(me.clone()), false)
        {
            return None;
        }
        let current: Policy = parse(me.attributes().get(pen::ATTRIBUTE))?;
        (current == *policy).then_some(policy)
    }

    /// Invoked on track/metadata/connection changes and when the local watch
    /// set changes. Do not poll all participants at the video frame rate.
    pub(super) fn sync(&mut self, viewing: bool, watched: &BTreeSet<String>) {
        self.view.room = room_permission(&self.room);
        let mut available = BTreeMap::new();
        if viewing {
            for publisher in watched {
                if let Some(policy) = self.available(publisher) {
                    available.insert(publisher.clone(), policy.track);
                }
            }
        }
        if let Some(writer) = &self.writer {
            if !available.contains_key(&writer.publisher)
                || self.available(&writer.publisher).as_ref() != Some(&writer.policy)
            {
                self.stop();
            }
        }
        if !self.view.incoming.is_empty() && self.enabled().is_none() {
            self.clear();
        }
        self.view.available = Arc::new(available);
        self.update();
    }

    pub(super) fn publication(&mut self, published: Option<&Published>) {
        let track = published.map(|p| p.sid.as_str());
        if track == self.host.as_ref().map(|h| h.track.as_str())
            && self
                .host
                .as_ref()
                .is_none_or(|h| self.room.local_participant().sid().as_str() == h.sid)
        {
            return;
        }
        self.clear();
        self.readers.clear();
        self.host = None;
        self.view.mode = None;
        self.view.pending = false;
        #[cfg(windows)]
        {
            self.overlay =
                published.and_then(|p| super::super::pen_overlay::Overlay::new(&p.selection));
        }
        if let Some(track) = track {
            self.host = Some(Host {
                track: track.into(),
                sid: self.room.local_participant().sid().to_string(),
                policy: None,
                pending: None,
                retry: None,
                attempts: 0,
            });
            self.policy(None);
        }
        self.update();
    }

    pub(super) fn running(&self) -> bool {
        self.writer.is_some()
            || self.host.as_ref().is_some_and(|h| h.retry.is_some())
            || !self.view.incoming.is_empty()
    }

    pub(super) fn tick(&mut self) {
        let mut changed =
            pen::expire(&mut self.view.incoming) | pen::expire(&mut self.view.outgoing);
        if self
            .host
            .as_ref()
            .and_then(|h| h.retry)
            .is_some_and(|t| t <= Instant::now())
        {
            self.policy(None);
            changed = true;
        }
        if let Some(writer) = &self.writer {
            if writer.lease.as_ref().is_some_and(|l| l.until <= self.now()) {
                self.stop();
                changed = true;
            } else if writer.renew <= Instant::now() {
                self.acquire();
            }
        }
        if changed {
            self.update();
        }
    }

    pub(super) async fn command(
        &mut self,
        cmd: Command,
        viewing: bool,
        watched: &BTreeSet<String>,
    ) {
        match cmd {
            Command::Set(mode) => self.policy(Some(mode)),
            Command::Blocked(users) => {
                if self.blocked == users {
                    return;
                }
                self.blocked = users;
                self.clear();
                self.sync(viewing, watched);
                return;
            }
            Command::Begin { publisher, track } => {
                self.stop();
                if viewing && watched.contains(&publisher) {
                    if let Some(policy) = self.available(&publisher).filter(|p| p.track == track) {
                        self.view.active = Some(track);
                        self.writer = Some(Writer {
                            publisher,
                            policy,
                            lease: None,
                            pending: None,
                            renew: Instant::now(),
                            seq: 0,
                        });
                        self.acquire();
                    }
                }
            }
            Command::Stop => self.stop(),
            Command::Draw { track, points } => {
                let Some(writer) = self
                    .writer
                    .as_ref()
                    .filter(|w| w.policy.track == track && w.lease.is_some())
                else {
                    return;
                };
                if !viewing
                    || !watched.contains(&writer.publisher)
                    || self.available(&writer.publisher).as_ref() != Some(&writer.policy)
                    || writer.lease.as_ref().unwrap().until <= self.now()
                {
                    self.stop();
                    self.update();
                    return;
                }
                let writer = self.writer.as_mut().unwrap();
                writer.seq = writer.seq.saturating_add(1);
                let Some(payload) =
                    pen::encode(&writer.lease.as_ref().unwrap().token, writer.seq, &points)
                else {
                    return;
                };
                let packet = livekit::DataPacket {
                    payload,
                    topic: Some(pen::TOPIC.into()),
                    reliable: true,
                    destination_identities: vec![writer.publisher.clone().into()],
                };
                if matches!(
                    tokio::time::timeout(
                        Duration::from_millis(150),
                        self.room.local_participant().publish_data(packet)
                    )
                    .await,
                    Ok(Ok(_))
                ) {
                    pen::push(&mut self.view.outgoing, points);
                } else {
                    self.stop();
                }
            }
        }
        self.update();
    }

    pub(super) fn left(&mut self, sid: &str) {
        self.readers.remove(sid);
    }
    pub(super) fn receive(&mut self, peer: &RemoteParticipant, bytes: &[u8]) {
        if !pen::valid_size(bytes.len()) || self.host.is_none() || !self.rate.allows(90) {
            return;
        }
        let id = peer.identity();
        let sid = peer.sid();
        // Bound the cost of malformed packets as well, without allowing a
        // single peer to spend the room budget on rejected data.
        let reader = self.readers.entry(sid.to_string()).or_default();
        if !reader.rate.allows(30) {
            return;
        }
        reader.rate.count += 1;
        let Some(policy) = self.enabled() else {
            return;
        };
        if self.blocked.contains(id.as_str())
            || !trusted(&Participant::Remote(peer.clone()), true)
            || self
                .room
                .remote_participants()
                .get(&id)
                .is_none_or(|p| p.sid() != sid)
        {
            return;
        }
        let Some(lease) = parse::<Lease>(peer.attributes().get(pen::TOPIC)) else {
            return;
        };
        if !lease.valid(sid.as_str(), policy, self.now()) {
            return;
        }
        let Some(entry) = self.readers.get_mut(sid.as_str()) else {
            return;
        };
        let previous = if entry.token == lease.token {
            entry.sequence
        } else {
            0
        };
        let Some((seq, points)) = pen::decode(bytes, &lease.token, previous) else {
            return;
        };
        entry.sequence = seq;
        entry.token = lease.token;
        self.rate.count += 1;
        pen::push(&mut self.view.incoming, points);
        #[cfg(windows)]
        if let Some(overlay) = &mut self.overlay {
            overlay.show(&self.view.incoming);
        }
        self.update();
    }
}
