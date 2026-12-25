//! Room-scoped automatic per-sender keys. Wire format matches automaticEncryption.ts.
//! SDK-authenticated participant SIDs bind envelopes; no raw media key is sent to the SFU.
use aes_gcm::{
    aead::{Aead, KeyInit, Payload},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use hkdf::Hkdf;
use livekit::{
    e2ee::key_provider::{KeyProvider, KeyProviderOptions},
    prelude::*,
    DataPacket,
};
use p256::{elliptic_curve::sec1::ToSec1Point, PublicKey, SecretKey};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

pub const TOPIC: &str = "jubbio.voice.e2ee.v1";
const SALT: &[u8] = b"JubbioVoiceE2EEv1";
// Slot zero retains the v1 wire format. The remaining slots distinguish
// independent sender generations while packets are still in flight.
const SLOTS: u32 = 16;
const OVERLAP: Duration = Duration::from_millis(500);
const HELLO_DELAYS: [u64; 4] = [0, 1, 3, 10];
// Only when adding a legacy listener. Allow the current receivers to
// prepare slot zero before publishing there, well inside their overlap.
const LEGACY_PREPARE: Duration = Duration::from_millis(200);

fn media_index(generation: u32, indexed: bool) -> i32 {
    if indexed && generation > 0 {
        ((generation - 1) % SLOTS + 1) as i32
    } else {
        0
    }
}
#[derive(Serialize, Deserialize)]
struct Envelope {
    v: u8,
    #[serde(rename = "type")]
    kind: String,
    sid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    to: Option<String>,
    point: String,
    #[serde(default)]
    indexed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    slot: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    generation: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nonce: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<String>,
}
struct Peer {
    point: String,
    indexed: bool,
    generation: Option<u32>,
    hello_at: Option<Instant>,
}
pub struct Exchange {
    pub provider: KeyProvider,
    secret: SecretKey,
    point: String,
    media: Zeroizing<Vec<u8>>,
    generation: u32,
    slot: i32,
    legacy_switch: Option<Instant>,
    retiring: HashMap<ParticipantIdentity, (Instant, i32)>,
    peers: HashMap<String, Peer>,
    started: Instant,
    retry: usize,
}
impl Exchange {
    pub fn new() -> Self {
        // p256 0.14 wants a `rand_core` 0.10 generator; the operating system's one fills the scalar here
        // (a value outside 1..order is drawn again, which practically never happens for P-256)
        let secret = loop {
            let mut bytes = Zeroizing::new([0u8; 32]);
            OsRng.fill_bytes(bytes.as_mut());
            if let Ok(secret) = SecretKey::from_slice(bytes.as_ref()) {
                break secret;
            }
        };
        let point = STANDARD.encode(secret.public_key().to_sec1_point(false).as_bytes());
        let mut media = Zeroizing::new(vec![0; 32]);
        OsRng.fill_bytes(&mut media);
        Self {
            provider: KeyProvider::new(KeyProviderOptions {
                key_ring_size: 1 + SLOTS as i32,
                ..KeyProviderOptions::default()
            }),
            secret,
            point,
            media,
            generation: 0,
            slot: 0,
            legacy_switch: None,
            retiring: HashMap::new(),
            peers: HashMap::new(),
            started: Instant::now(),
            retry: 0,
        }
    }
    fn install_local(&self, room: &Room) {
        let local = room.local_participant();
        if self.provider.set_key(&local.identity(), self.slot, self.media.to_vec()) {
            room.e2ee_manager().set_sender_key_index(&local, self.slot);
        }
    }
    pub fn begin(&mut self, room: &Room) {
        self.started = Instant::now();
        self.retry = 0;
        self.install_local(room);
    }
    fn retire_old_keys(&mut self) {
        // Reinstalling the active slot in the native provider replaces its
        // handler. Only the current material survives the short playout window.
        self.retiring.retain(|identity, (at, slot)| {
            if at.elapsed() < OVERLAP {
                return true;
            }
            if let Some(current) = self.provider.get_key(identity, *slot) {
                self.provider.set_key(identity, *slot, current);
            }
            false
        });
    }
    pub async fn wait(exchange: Option<&Self>) {
        let next = exchange.and_then(|this| {
            let hello = HELLO_DELAYS
                .get(this.retry)
                .map(|s| this.started + Duration::from_secs(*s));
            this.retiring
                .values()
                .map(|(at, _)| *at + OVERLAP)
                .chain(hello)
                .chain(this.legacy_switch)
                .min()
        });
        match next {
            Some(at) => tokio::time::sleep_until(at.into()).await,
            None => std::future::pending().await,
        }
    }
    pub async fn maintain(&mut self, room: &Room) {
        if self.legacy_switch.is_some_and(|at| at <= Instant::now()) {
            self.legacy_switch = None;
            self.install_local(room);
            self.retiring
                .insert(room.local_participant().identity(), (Instant::now(), self.slot));
        }
        self.retire_old_keys();
        if HELLO_DELAYS
            .get(self.retry)
            .is_some_and(|s| self.started.elapsed() >= Duration::from_secs(*s))
        {
            self.retry += 1;
            self.hello(room, None).await;
        }
    }
    pub async fn hello(&self, room: &Room, identity: Option<String>) {
        self.send(
            room,
            Envelope {
                v: 1,
                kind: "hello".into(),
                indexed: true,
                slot: None,
                sid: room.local_participant().sid().to_string(),
                to: None,
                point: self.point.clone(),
                generation: None,
                nonce: None,
                key: None,
            },
            identity,
        )
        .await;
    }
    async fn send(&self, room: &Room, envelope: Envelope, identity: Option<String>) {
        let Ok(payload) = serde_json::to_vec(&envelope) else {
            return;
        };
        let _ = room
            .local_participant()
            .publish_data(DataPacket {
                payload,
                topic: Some(TOPIC.into()),
                reliable: true,
                destination_identities: identity.into_iter().map(Into::into).collect(),
            })
            .await;
    }
    fn cipher(&self, point: &[u8], context: &[u8]) -> Result<Aes256Gcm, ()> {
        let public = PublicKey::from_sec1_bytes(point).map_err(|_| ())?;
        let shared = p256::ecdh::diffie_hellman(self.secret.to_nonzero_scalar(), public.as_affine());
        let mut key = Zeroizing::new([0u8; 32]);
        Hkdf::<Sha256>::new(Some(SALT), shared.raw_secret_bytes())
            .expand(context, key.as_mut())
            .map_err(|_| ())?;
        Aes256Gcm::new_from_slice(key.as_ref()).map_err(|_| ())
    }
    pub async fn offer(&self, room: &Room, participant: &RemoteParticipant) {
        let Some(peer) = self.peers.get(&participant.sid().to_string()) else {
            return;
        };
        let sid = room.local_participant().sid().to_string();
        let to = participant.sid().to_string();
        let Ok(context) = context(&room.name(), &sid, &to, self.generation, self.slot) else {
            return;
        };
        let Ok(point) = decode(&peer.point, 65) else { return };
        let Ok(cipher) = self.cipher(&point, &context) else {
            return;
        };
        let mut nonce = [0u8; 12];
        OsRng.fill_bytes(&mut nonce);
        let Ok(sealed) = cipher.encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &self.media,
                aad: &context,
            },
        ) else {
            return;
        };
        self.send(
            room,
            Envelope {
                v: 1,
                kind: "key".into(),
                indexed: true,
                slot: (self.slot != 0).then_some(self.slot),
                sid,
                to: Some(to),
                point: self.point.clone(),
                generation: Some(self.generation),
                nonce: Some(STANDARD.encode(nonce)),
                key: Some(STANDARD.encode(sealed)),
            },
            Some(participant.identity().to_string()),
        )
        .await;
    }
    pub async fn receive(&mut self, room: &Room, participant: &RemoteParticipant, payload: &[u8]) {
        if payload.len() > 1024
            || room
                .remote_participants()
                .get(&participant.identity())
                .is_none_or(|p| p.sid() != participant.sid())
        {
            return;
        }
        let Ok(message) = serde_json::from_slice::<Envelope>(payload) else {
            return;
        };
        let sid = participant.sid().to_string();
        if message.v != 1 || message.sid != sid || !matches!(message.kind.as_str(), "hello" | "key") {
            return;
        }
        let Ok(point) = decode(&message.point, 65) else { return };
        if PublicKey::from_sec1_bytes(&point).is_err() {
            return;
        }
        if let Some(peer) = self.peers.get(&sid) {
            if peer.point != message.point {
                return;
            }
        } else {
            self.peers.insert(
                sid.clone(),
                Peer {
                    point: message.point,
                    indexed: message.indexed,
                    generation: None,
                    hello_at: None,
                },
            );
        }
        if message.kind == "hello" {
            let peer = self.peers.get_mut(&sid).unwrap();
            if peer.hello_at.is_some_and(|t| t.elapsed() < Duration::from_millis(500)) {
                return;
            }
            peer.hello_at = Some(Instant::now());
            if self.slot != 0 && !peer.indexed {
                // This offer also includes the legacy participant.
                self.rotate(room, true).await;
            } else {
                self.offer(room, participant).await;
            }
            self.hello(room, Some(participant.identity().to_string())).await;
            return;
        }
        let to = room.local_participant().sid().to_string();
        let (Some(generation), Some(nonce), Some(sealed)) = (message.generation, message.nonce, message.key) else {
            return;
        };
        let slot = message.slot.unwrap_or(0);
        if generation > 2147483647
            || (slot != 0 && slot != media_index(generation, message.indexed))
            || message.to.as_deref() != Some(to.as_str())
            || self.peers[&sid]
                .generation
                .is_some_and(|previous| generation <= previous)
        {
            return;
        }
        let (Ok(nonce), Ok(sealed), Ok(context)) = (
            decode(&nonce, 12),
            decode(&sealed, 48),
            context(&room.name(), &sid, &to, generation, slot),
        ) else {
            return;
        };
        let Ok(cipher) = self.cipher(&point, &context) else {
            return;
        };
        let Ok(clear) = cipher.decrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: &sealed,
                aad: &context,
            },
        ) else {
            return;
        };
        let clear = Zeroizing::new(clear);
        if clear.len() != 32 {
            return;
        }
        if self.provider.set_key(&participant.identity(), slot, clear.to_vec()) {
            if self.peers[&sid].generation.is_some() || self.retiring.contains_key(&participant.identity()) {
                self.retiring.insert(participant.identity(), (Instant::now(), slot));
            }
            self.peers.get_mut(&sid).unwrap().generation = Some(generation);
        }
    }
    pub async fn left(&mut self, room: &Room, participant: &RemoteParticipant) {
        let departed = self.peers.remove(&participant.sid().to_string());
        self.rotate(room, false).await;
        if departed.is_some_and(|p| p.generation.is_some()) {
            // Identities can rejoin with a different SID. Never leave the
            // previous session's slots attached to a future subscription.
            let identity = participant.identity();
            let already_rejoined = room
                .remote_participants()
                .get(&identity)
                .and_then(|p| self.peers.get(&p.sid().to_string()))
                .is_some_and(|p| p.generation.is_some());
            if !already_rejoined {
                self.retiring.remove(&identity);
                // VoiceKeyProvider erases the whole identity on an empty
                // update. A normal authenticated envelope always has 32 bytes.
                self.provider.set_key(&identity, 0, Vec::new());
            }
        }
    }
    async fn rotate(&mut self, room: &Room, legacy_join: bool) {
        // Any departure supersedes a pending compatibility switch.
        self.legacy_switch = None;
        self.generation = self.generation.saturating_add(1);
        self.slot = media_index(self.generation, self.peers.values().all(|p| p.indexed));
        OsRng.fill_bytes(&mut self.media);
        let participants = room.remote_participants();
        // Start the offers first, but never let a blocked data channel defer
        // local rotation. The preceding slot is only for packets in flight.
        let offers = futures_util::future::join_all(participants.values().map(|p| self.offer(room, p)));
        if legacy_join {
            offers.await;
            self.legacy_switch = Some(Instant::now() + LEGACY_PREPARE);
            return;
        }
        tokio::join!(biased; offers, async { self.install_local(room) });
        self.retiring
            .insert(room.local_participant().identity(), (Instant::now(), self.slot));
    }
}
fn context(room: &str, sender: &str, receiver: &str, generation: u32, slot: i32) -> Result<Vec<u8>, ()> {
    if slot != 0 {
        return serde_json::to_vec(&(TOPIC, room, sender, receiver, generation, slot)).map_err(|_| ());
    }
    serde_json::to_vec(&(TOPIC, room, sender, receiver, generation)).map_err(|_| ())
}
fn decode(text: &str, length: usize) -> Result<Vec<u8>, ()> {
    if text.len() > 256 {
        return Err(());
    }
    let bytes = STANDARD.decode(text).map_err(|_| ())?;
    if bytes.len() != length || STANDARD.encode(&bytes) != text {
        return Err(());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_keys_overlap_briefly_and_only_the_active_slot_survives() {
        let mut exchange = Exchange::new();
        let id = ParticipantIdentity::from("sender".to_owned());
        assert_eq!(media_index(1, false), 0);
        assert_eq!(media_index(0, true), 0);
        assert_eq!(media_index(SLOTS + 1, true), 1);
        for slot in 0..=2 {
            assert!(exchange.provider.set_key(&id, slot, vec![slot as u8; 32]));
        }
        exchange.retiring.insert(id.clone(), (Instant::now(), 2));
        exchange.retire_old_keys();
        assert!(exchange.provider.get_key(&id, 0).is_none());
        assert!(exchange.provider.get_key(&id, 1).is_some());
        exchange.retiring.insert(id.clone(), (Instant::now() - OVERLAP, 2));
        exchange.retire_old_keys();
        assert!(exchange.retiring.is_empty());
        assert!(exchange.provider.get_key(&id, 0).is_none());
        assert!(exchange.provider.get_key(&id, 1).is_none());
        assert_eq!(exchange.provider.get_key(&id, 2), Some(vec![2; 32]));
        assert!(exchange.provider.set_key(&id, 0, Vec::new()));
        assert!(exchange.provider.get_key(&id, 2).is_none());
        assert!(exchange.provider.get_key(&id, 0).is_none());
    }

    #[test]
    fn explicit_rotation_and_ratchet_are_per_sender() {
        let provider = Exchange::new().provider;
        let a = "a".to_string().into();
        let b = "b".to_string().into();
        assert!(provider.set_key(&a, 0, vec![1; 32]));
        assert!(provider.set_key(&b, 0, vec![2; 32]));
        let ratcheted = provider.ratchet_key(&a, 0).unwrap();
        assert_ne!(ratcheted, vec![1; 32]);
        assert_eq!(provider.get_key(&a, 0), Some(ratcheted));
        assert!(provider.set_key(&a, 0, vec![3; 32]));
        assert_eq!(provider.get_key(&a, 0), Some(vec![3; 32]));
        assert_eq!(provider.get_key(&b, 0), Some(vec![2; 32]));
    }

    #[test]
    fn browser_envelope_vector_and_context_authentication() {
        let mut exchange = Exchange::new();
        let mut scalar = [0u8; 32];
        scalar[31] = 2;
        exchange.secret = SecretKey::from_slice(&scalar).unwrap();
        let point = decode(
            "BGsX0fLhLEJH+Lzm5WOkQPJ3A32BLeszoPShOUXYmMKWT+NC4v4af5uO5+tKfA+eFivOM1drMV7Oy7ZAaDe/UfU=",
            65,
        )
        .unwrap();
        let aad = context("room", "PA_a", "PA_b", 0, 0).unwrap();
        let cipher = exchange.cipher(&point, &aad).unwrap();
        let sealed = decode("8WXQLH0TrnN+qUo9h5MgHSGDY2DwYyJzTdXkGA3e5NrJEYC7mmplcSgw4wf3yCBu", 48).unwrap();
        let nonce: Vec<u8> = (0..12).collect();
        let clear = cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &sealed,
                    aad: &aad,
                },
            )
            .unwrap();
        assert_eq!(clear, (0u8..32).collect::<Vec<_>>());
        let wrong = context("room", "PA_a", "other-session", 0, 0).unwrap();
        assert!(cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &sealed,
                    aad: &wrong
                }
            )
            .is_err());
        assert!(decode("?", 65).is_err());
        assert!(PublicKey::from_sec1_bytes(&[0; 65]).is_err());
    }
}
