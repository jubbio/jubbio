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
#[derive(Serialize, Deserialize)]
struct Envelope {
    v: u8,
    #[serde(rename = "type")]
    kind: String,
    sid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    to: Option<String>,
    point: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    generation: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nonce: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    key: Option<String>,
}
struct Peer {
    point: String,
    generation: Option<u32>,
    hello_at: Option<Instant>,
}
pub struct Exchange {
    pub provider: KeyProvider,
    secret: SecretKey,
    point: String,
    media: Zeroizing<Vec<u8>>,
    generation: u32,
    peers: HashMap<String, Peer>,
    started: Instant,
    retry: usize,
}
impl Exchange {
    pub fn retries_pending(&self) -> bool {
        self.retry < 4
    }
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
            provider: KeyProvider::new(KeyProviderOptions::default()),
            secret,
            point,
            media,
            generation: 0,
            peers: HashMap::new(),
            started: Instant::now(),
            retry: 0,
        }
    }
    pub fn install_local(&self, room: &Room) {
        self.provider
            .set_key(&room.local_participant().identity(), 0, self.media.to_vec());
    }
    pub fn begin(&mut self, room: &Room) {
        self.started = Instant::now();
        self.retry = 0;
        self.install_local(room);
    }
    pub fn retry_due(&mut self) -> bool {
        let delays = [0, 1, 3, 10];
        if self.retry < delays.len() && self.started.elapsed() >= Duration::from_secs(delays[self.retry]) {
            self.retry += 1;
            true
        } else {
            false
        }
    }
    pub async fn hello(&self, room: &Room, identity: Option<String>) {
        self.send(
            room,
            Envelope {
                v: 1,
                kind: "hello".into(),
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
        let Ok(context) = context(&room.name(), &sid, &to, self.generation) else {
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
            self.offer(room, participant).await;
            self.hello(room, Some(participant.identity().to_string())).await;
            return;
        }
        let to = room.local_participant().sid().to_string();
        let (Some(generation), Some(nonce), Some(sealed)) = (message.generation, message.nonce, message.key) else {
            return;
        };
        if generation > 2147483647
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
            context(&room.name(), &sid, &to, generation),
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
        if self.provider.set_key(&participant.identity(), 0, clear.to_vec()) {
            self.peers.get_mut(&sid).unwrap().generation = Some(generation);
        }
    }
    pub async fn left(&mut self, room: &Room, participant: &RemoteParticipant) {
        self.peers.remove(&participant.sid().to_string());
        self.generation = self.generation.saturating_add(1);
        OsRng.fill_bytes(&mut self.media);
        self.install_local(room);
        for peer in room.remote_participants().values() {
            self.offer(room, peer).await;
        }
    }
}
fn context(room: &str, sender: &str, receiver: &str, generation: u32) -> Result<Vec<u8>, ()> {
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
        let aad = context("room", "PA_a", "PA_b", 0).unwrap();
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
        let wrong = context("room", "PA_a", "other-session", 0).unwrap();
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
