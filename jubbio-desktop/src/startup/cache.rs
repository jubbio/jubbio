//! A presentation snapshot. No Session, websocket cursor, voice connection,
//! authentication response, pending requests or optimistic writes are restored.
use super::*;
use crate::{
    app_api::{CurrentUser, DMChannel, Friend, GuildSummary},
    gw_stores::GatewayStores,
    unread::Unread,
};
use aes_gcm::{
    aead::{AeadInPlace, KeyInit},
    Aes256Gcm, Nonce,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::{Read, Write},
    path::Path,
    sync::Mutex,
};

const LIMIT: u64 = 16 * 1024 * 1024;
const HEADER: &[u8] = b"JBC1";
static WRITER: Mutex<()> = Mutex::new(());

// Stop serialization at the disk budget too. Especially large forum and
// member caches must not allocate an unbounded JSON buffer during gameplay.
struct Bounded<'a>(&'a mut Vec<u8>);

impl Write for Bounded<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.0.len() + buf.len() + 16 > LIMIT as usize {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Snapshot {
    pub me: CurrentUser,
    pub guilds: Vec<GuildSummary>,
    #[serde(skip)]
    pub expanded: std::collections::HashSet<String>,
    pub dms: Vec<DMChannel>,
    pub friends: Vec<Friend>,
    pub stores: GatewayStores,
    pub unread: Unread,
    pub guild_rows: HashMap<String, Value>,
    pub inbox: Vec<crate::inbox::Item>,
    pub markers: Value,
    pub bookmarks: Vec<crate::inbox::Item>,
    pub sidebar: crate::sidebar::CachedSidebar,
}

impl Snapshot {
    pub fn capture(view: &HomeView) -> Option<Self> {
        let data = view.data()?;
        Some(Self {
            me: data.me.clone(),
            guilds: data.guilds.clone(),
            expanded: Default::default(),
            dms: data.dms.clone(),
            friends: data.friends.clone(),
            stores: view.stores.clone(),
            unread: view.unread.clone(),
            guild_rows: view.guild_rows.clone(),
            inbox: view.inbox.rows.clone(),
            markers: view.inbox.markers.clone(),
            bookmarks: view.inbox.bookmarks_rows.clone(),
            sidebar: view.home_sidebar.cached(),
        })
    }

    pub fn install(self, view: &mut HomeView, incoming: Option<&mut HomeData>) {
        let data = match incoming {
            Some(data) => data,
            None => match view.data_mut() {
                Some(data) => data,
                None => return,
            },
        };
        if data.me.id != self.me.id {
            return;
        }
        let owner = data.me.id;
        if data.me == self.me {
            data.me = self.me;
        }
        data.guilds = self.guilds;
        data.dms = self.dms;
        data.friends = self.friends;
        view.stores = self.stores;
        view.stores.stale_emojis = view.stores.guild_emojis.keys().cloned().collect();
        view.unread = self.unread;
        view.guild_rows = self.guild_rows;
        view.inbox.rows = self.inbox;
        view.inbox.markers = self.markers;
        view.inbox.bookmarks_rows = self.bookmarks;
        view.home_sidebar = crate::sidebar::State::restore(owner, self.sidebar);
    }

    fn encode(mut self, key: &[u8; 32], scope: &[u8]) -> Option<Vec<u8>> {
        for dm in &mut self.dms {
            dm.active_call = None;
        }
        for guild in &mut self.guilds {
            guild.permissions = None;
            guild.is_owner = None;
        }
        for guild in self.guild_rows.values_mut().filter_map(Value::as_object_mut) {
            for field in [
                "voice_states",
                "permissions",
                "effective_permissions",
                "is_owner",
                "owner_bypass",
                "timeout_until",
                "timeout_reason",
            ] {
                guild.remove(field);
            }
        }
        // Reject unexpected credentials in extensible JSON fields. Never write
        // the unfiltered READY envelope, even to a temporary file.
        let mut bytes = Vec::with_capacity(4096);
        bytes.extend_from_slice(HEADER);
        let nonce = rand::random::<[u8; 12]>();
        bytes.extend_from_slice(&nonce);
        let start = bytes.len();
        if serde_json::to_writer(Bounded(&mut bytes), &self).is_err() {
            // Keep the visible account, unread counters and conversation
            // lists even if the secondary stores exceed the cache budget.
            bytes.truncate(start);
            self.guild_rows.clear();
            self.stores.profiles = Default::default();
            self.stores.forum_threads.clear();
            self.stores.guild_details.clear();
            self.stores.users.clear();
            self.stores.presence.clear();
            self.stores.guild_emojis.clear();
            self.stores.guild_roles.clear();
            self.stores.bookmarks.clear();
            self.inbox.clear();
            self.bookmarks.clear();
            serde_json::to_writer(Bounded(&mut bytes), &self).ok()?;
        }
        let json = std::str::from_utf8(&bytes[start..]).ok()?;
        if [
            "\"access_token\":",
            "\"refresh_token\":",
            "\"token\":",
            "\"session_id\":",
            "\"livekit_token\":",
        ]
        .iter()
        .any(|field| json.contains(field))
        {
            return None;
        }
        let cipher = Aes256Gcm::new_from_slice(key).ok()?;
        let tag = cipher
            .encrypt_in_place_detached(Nonce::from_slice(&nonce), scope, &mut bytes[start..])
            .ok()?;
        bytes.extend_from_slice(&tag);
        Some(bytes)
    }

    fn decode(bytes: &mut [u8], key: &[u8; 32], scope: &[u8]) -> Option<Self> {
        if bytes.len() < 32 || bytes.len() as u64 > LIMIT || !bytes.starts_with(HEADER) {
            return None;
        }
        let (header, body) = bytes.split_at_mut(16);
        let (json, tag) = body.split_at_mut(body.len() - 16);
        let cipher = Aes256Gcm::new_from_slice(key).ok()?;
        cipher
            .decrypt_in_place_detached(
                Nonce::from_slice(&header[4..]),
                scope,
                json,
                aes_gcm::Tag::from_slice(tag),
            )
            .ok()?;
        serde_json::from_slice(json).ok()
    }

    pub fn load(base: &str, account: &store::Account) -> Option<Self> {
        let path = store::startup_path(base, account.user_id)?;
        let file = std::fs::File::open(path).ok()?;
        let len = file.metadata().ok()?.len();
        if !(32..=LIMIT).contains(&len) {
            return None;
        }
        let key = store::startup_key(base, account.user_id, false)?;
        let mut bytes = Vec::with_capacity(len as usize);
        file.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
        let mut snapshot = Self::decode(&mut bytes, &key, &scope(base, account))?;
        if snapshot.me.id != account.user_id {
            return None;
        }
        snapshot.dms.retain_mut(|dm| dm.resolve_peer(account.user_id));
        snapshot.expanded = crate::rail::load_expanded(account.user_id);
        Some(snapshot)
    }

    pub fn save(self, epoch: u64) -> Option<()> {
        let _guard = WRITER.lock().ok()?;
        let base = crate::api::base_url();
        let user = self.me.id;
        let account = store::active_account(&base).filter(|a| a.user_id == user)?;
        if epoch != EPOCH.load(Ordering::Acquire) {
            return None;
        }
        let path = store::startup_path(&base, user)?;
        let key = store::startup_key(&base, user, true)?;
        let bytes = self.encode(&key, &scope(&base, &account))?;
        write(&path, &bytes, || {
            epoch == EPOCH.load(Ordering::Acquire) && store::active_account(&base).as_ref() == Some(&account)
        })
    }
}

fn scope(base: &str, account: &store::Account) -> Vec<u8> {
    format!("JBC1/{base}/{}/{}", account.user_id, account.added_at).into_bytes()
}

fn write(path: &Path, bytes: &[u8], current: impl FnOnce() -> bool) -> Option<()> {
    std::fs::create_dir_all(path.parent()?).ok()?;
    let temp = path.with_extension(format!("{}.tmp", rand::random::<u64>()));
    let mut file = std::fs::File::create_new(&temp).ok()?;
    let result = file.write_all(bytes);
    drop(file);
    if result.is_ok() && current() && std::fs::rename(&temp, path).is_ok() {
        return Some(());
    }
    let _ = std::fs::remove_file(temp);
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture() -> Snapshot {
        let mut s = Snapshot::default();
        s.me.id = 123;
        s.me.username = "cached-name".into();
        s.me.settings = json!({"appearance":{"theme":"light"}});
        s.guilds.push(GuildSummary {
            id: "10".into(),
            permissions: Some("8".into()),
            ..Default::default()
        });
        s.guild_rows.insert(
            "10".into(),
            json!({"id":"10","channels":[{"id":"15"}],"voice_states":[{"token":"secret"}]}),
        );
        s.dms.push(DMChannel {
            id: "12".into(),
            channel_id: "12".into(),
            active_call: Some(json!({"token":"secret"})),
            last_message: Some(crate::app_api::DMLastMessage {
                id: "987".into(),
                content: "private text".into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        s.friends.push(Friend {
            friend_id: 22,
            ..Default::default()
        });
        s.stores.extra.voice_move = Some(json!({"token":"secret"}));
        s.stores.voice_session = Some(json!({"token":"secret"}));
        s.stores.permissions.insert("10".into(), json!({"owner":true}));
        s.stores
            .guild_emojis
            .entry("10".into())
            .or_default()
            .insert("100".into(), json!({"name":"wave"}));
        s.stores.profiles.users.entry(22).or_default().note = Some(Some("note".into()));
        s.stores.channel_notification_pending.insert("15".into());
        s.inbox.push(crate::inbox::Item {
            id: "m1".into(),
            kind: "mention",
            title: "item".into(),
            body: String::new(),
            avatar: None,
            channel: Some("15".into()),
            guild: Some("10".into()),
            message: None,
            created: 1,
            read: false,
            raw: json!({}),
        });
        s.unread.message("15", Some("10"), true);
        s
    }

    #[test]
    fn cold_start_encrypted_roundtrip_is_bound_to_account_and_skips_live_state() {
        let key = [7; 32];
        let mut bytes = fixture().encode(&key, b"host/A/1").unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("private text"));
        assert!(Snapshot::decode(&mut bytes.clone(), &key, b"host/B/1").is_none());
        assert!(Snapshot::decode(&mut bytes.clone(), &key, b"host/A/2").is_none());
        assert!(Snapshot::decode(&mut bytes.clone(), &[8; 32], b"host/A/1").is_none());
        assert!(Snapshot::decode(&mut bytes[..20], &key, b"host/A/1").is_none());
        let mut corrupt = bytes.clone();
        corrupt[17] ^= 1;
        assert!(Snapshot::decode(&mut corrupt, &key, b"host/A/1").is_none());
        let s = Snapshot::decode(&mut bytes, &key, b"host/A/1").unwrap();
        assert_eq!(s.me.username, "cached-name");
        assert_eq!(s.dms[0].last_message.as_ref().unwrap().content, "private text");
        assert!(
            s.dms[0].active_call.is_none() && s.stores.voice_session.is_none() && s.stores.extra.voice_move.is_none()
        );
        assert!(s.stores.permissions.is_empty() && s.guilds[0].permissions.is_none());
        assert!(s.stores.channel_notification_pending.is_empty());
        assert_eq!(s.guild_rows["10"]["channels"][0]["id"], "15");
        assert!(s.guild_rows["10"].get("voice_states").is_none());
        assert_eq!(s.stores.guild_emojis["10"]["100"]["name"], "wave");
        assert_eq!(s.inbox[0].kind, "mention");
        assert_eq!(s.friends[0].friend_id, 22);
        assert_eq!(s.stores.profiles.users[&22].note, Some(Some("note".into())));
        assert_eq!(s.unread.channel("15").mentions, 1);
    }

    #[test]
    fn cold_start_stale_writer_cannot_replace_a_newer_snapshot() {
        let path = std::env::temp_dir().join(format!("jubbio-snapshot-{}.bin", rand::random::<u64>()));
        write(&path, b"old", || true).unwrap();
        write(&path, b"new", || true).unwrap();
        assert!(write(&path, b"stale", || false).is_none());
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn cold_start_does_not_persist_embedded_credentials_or_unbounded_secondary_data() {
        let mut unsafe_snapshot = fixture();
        unsafe_snapshot
            .stores
            .users
            .insert("42".into(), json!({"nested":{"refresh_token":"secret"}}));
        assert!(unsafe_snapshot.encode(&[1; 32], b"bench").is_none());
        let mut oversized = fixture();
        oversized
            .stores
            .users
            .insert("42".into(), Value::String("x".repeat(LIMIT as usize)));
        let mut bytes = oversized.encode(&[2; 32], b"bench").unwrap();
        assert!(bytes.len() < LIMIT as usize);
        let core = Snapshot::decode(&mut bytes, &[2; 32], b"bench").unwrap();
        assert_eq!(core.me.id, 123);
        assert_eq!(core.dms.len(), 1);
        assert!(core.stores.users.is_empty());
    }

    #[test]
    fn cold_start_large_account() {
        let mut s = fixture();
        s.guilds = (1..=80)
            .map(|i| GuildSummary {
                id: i.to_string(),
                name: format!("Server {i}"),
                ..Default::default()
            })
            .collect();
        for guild in &s.guilds {
            s.guild_rows.insert(
                guild.id.clone(),
                json!({"id":guild.id,"name":guild.name,
                "channels":(1..=30).map(|i| json!({"id":i,"name":format!("Channel {i}")})).collect::<Vec<_>>()}),
            );
        }
        s.dms = (1..=400)
            .map(|i| DMChannel {
                id: i.to_string(),
                channel_id: i.to_string(),
                ..s.dms[0].clone()
            })
            .collect();
        s.friends = (1..=800)
            .map(|i| Friend {
                friend_id: i,
                ..Default::default()
            })
            .collect();
        let mut bytes = s.encode(&[1; 32], b"bench").unwrap();
        let t = Instant::now();
        let s = Snapshot::decode(&mut bytes, &[1; 32], b"bench").unwrap();
        eprintln!(
            "synthetic cache: {} bytes, decrypt + decode {:?}",
            bytes.len(),
            t.elapsed()
        );
        assert_eq!((s.guilds.len(), s.dms.len(), s.friends.len()), (80, 400, 800));
    }
}
