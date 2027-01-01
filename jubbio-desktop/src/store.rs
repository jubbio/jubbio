//! Saved accounts (the web app's `accountStore`).
//! Account metadata lives in the OS data directory (`%APPDATA%\Jubbio` on Windows);
//! refresh tokens are kept in the system credential store (never in the JSON file).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const SERVICE: &str = "jubbio-native";
static CREDENTIALS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Account {
    pub user_id: i64,
    pub username: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub added_at: i64,
}

impl Account {
    pub fn title(&self) -> String {
        self.display_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.username.clone())
    }
}

fn file_path() -> Option<PathBuf> {
    Some(crate::platform::data_dir()?.join("accounts.json"))
}

pub(crate) fn sidebar_tasks_seen(user: i64) -> Vec<String> {
    file_path().and_then(|p| std::fs::read(p.with_file_name(format!("tasks-seen-{user}.json"))).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

pub(crate) fn save_sidebar_tasks_seen(user: i64, seen: &[String]) {
    let Some(path) = file_path().map(|p| p.with_file_name(format!("tasks-seen-{user}.json"))) else { return };
    if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
    if let Ok(bytes) = serde_json::to_vec(seen) { let _ = std::fs::write(path, bytes); }
}

/// Reuses the Electron installation identifier in its Jubbio user data directory.
pub fn installation_id() -> Option<&'static str> {
    static ID: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    ID.get_or_init(load_installation_id).as_deref()
}

fn load_installation_id() -> Option<String> {
    use rand::RngCore;
    use std::io::{ErrorKind, Write};

    fn read(path: &std::path::Path) -> std::io::Result<Option<String>> {
        let value = std::fs::read_to_string(path)?;
        let value = value.trim().to_ascii_lowercase();
        let bytes = value.as_bytes();
        let valid = bytes.len() == 36
            && bytes[14] == b'4'
            && b"89ab".contains(&bytes[19])
            && bytes.iter().enumerate().all(|(i, byte)| {
                if [8, 13, 18, 23].contains(&i) {
                    *byte == b'-'
                } else {
                    byte.is_ascii_hexdigit()
                }
            });
        Ok(valid.then_some(value))
    }

    let path = file_path()?.with_file_name("installation-id-v1");
    match read(&path) {
        Ok(id) => return id,
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    std::fs::create_dir_all(path.parent()?).ok()?;
    // Someone who comes from the Electron app keeps its identifier: the sessions imported from it (legacy_session.rs)
    // were issued to that installation, and the server may tie a refresh token to it.
    let inherited = crate::legacy_session::electron_dir()
        .map(|dir| dir.join("installation-id-v1"))
        .and_then(|legacy| read(&legacy).ok().flatten());
    let id = match inherited {
        Some(id) => id,
        None => {
            let mut bytes = [0; 16];
            rand::rngs::OsRng.try_fill_bytes(&mut bytes).ok()?;
            bytes[6] = (bytes[6] & 0x0f) | 0x40;
            bytes[8] = (bytes[8] & 0x3f) | 0x80;
            let mut id = String::with_capacity(36);
            for (index, byte) in bytes.iter().enumerate() {
                use std::fmt::Write as _;
                if [4, 6, 8, 10].contains(&index) {
                    id.push('-');
                }
                write!(id, "{byte:02x}").ok()?;
            }
            id
        }
    };
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut file) => {
            file.write_all(id.as_bytes()).ok()?;
            Some(id)
        }
        Err(error) if error.kind() == ErrorKind::AlreadyExists => read(&path).ok().flatten(),
        Err(_) => None,
    }
}

fn channel_preferences_path(user: i64) -> Option<PathBuf> {
    Some(file_path()?.with_file_name(format!("channels-{user}.json")))
}

#[derive(Default, Serialize, Deserialize)]
struct SavedAccounts {
    accounts: Vec<Account>,
    active_user: Option<i64>,
}

impl SavedAccounts {
    fn activate(&mut self, user_id: i64) -> bool {
        let Some(index) = self.accounts.iter().position(|account| account.user_id == user_id) else {
            return false;
        };
        if self.active_user == Some(user_id) && index == 0 {
            return false;
        }
        self.active_user = Some(user_id);
        let account = self.accounts.remove(index);
        self.accounts.insert(0, account);
        true
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AccountFile {
    Current(SavedAccounts),
    Legacy(Vec<Account>),
}

impl AccountFile {
    fn into_saved(self) -> SavedAccounts {
        match self {
            Self::Current(saved) => saved,
            Self::Legacy(accounts) => {
                let active_user = accounts.first().map(|account| account.user_id);
                SavedAccounts { accounts, active_user }
            }
        }
    }
}

fn credential_service(base: &str) -> Option<String> {
    credential_service_for(base, cfg!(debug_assertions))
}

fn credential_service_for(base: &str, development: bool) -> Option<String> {
    use sha2::{Digest, Sha256};

    let url = reqwest::Url::parse(base).ok()?;
    // The local debug gateway uses HTTP. Keep its account list and keyring
    // entries scoped to its exact endpoint, including the port.
    let local_dev = development
        && url.scheme() == "http"
        && url.host_str().is_some_and(|host| {
            matches!(host, "localhost" | "[::1]") || host.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
        });
    if !(url.scheme() == "https" || local_dev) || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    if base == crate::api::DEFAULT_BASE_URL {
        return Some(SERVICE.to_string());
    }
    Some(format!("{SERVICE}-{:x}", Sha256::digest(base.as_bytes())))
}

fn account_path(base: &str) -> Option<PathBuf> {
    let path = file_path()?;
    match credential_service(base).as_deref() {
        Some(SERVICE) => Some(path),
        Some(service) => Some(path.with_file_name(format!("{service}-accounts.json"))),
        None => None,
    }
}

pub(crate) fn drafts_path(base: &str, user_id: i64) -> Option<PathBuf> {
    let service = credential_service(base)?;
    Some(crate::platform::prefs_dir()?.join(format!("{service}-drafts-{user_id}.json")))
}

fn read_accounts(base: &str) -> SavedAccounts {
    account_path(base)
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|json| serde_json::from_str::<AccountFile>(&json).ok())
        .map(AccountFile::into_saved)
        .unwrap_or_default()
}

/// The list as it can be changed. A missing file is an empty list; a file that exists but cannot be read is not
/// replaced (`None`); a file that cannot be parsed is kept under another name before a new list starts.
fn read_accounts_for_update(base: &str) -> Option<SavedAccounts> {
    let Some(path) = account_path(base) else { return Some(SavedAccounts::default()) };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Some(SavedAccounts::default()),
        Err(_) => {
            crate::diagnostics::record("Could not read the saved accounts; the list was left as it is");
            return None;
        }
    };
    match serde_json::from_str::<AccountFile>(&text) {
        Ok(file) => Some(file.into_saved()),
        Err(_) => {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|time| time.as_secs())
                .unwrap_or(0);
            let backup = path.with_extension(format!("json.damaged-{stamp}"));
            if std::fs::rename(&path, &backup).is_err() {
                crate::diagnostics::record("Could not set the damaged account list aside; the list was left as it is");
                return None;
            }
            crate::diagnostics::record("The saved accounts could not be parsed; the damaged file was kept");
            Some(SavedAccounts::default())
        }
    }
}

pub fn load(base: &str) -> Vec<Account> {
    read_accounts(base).accounts
}

pub fn active_account(base: &str) -> Option<Account> {
    let saved = read_accounts(base);
    let user_id = saved.active_user?;
    saved.accounts.into_iter().find(|account| account.user_id == user_id)
}

fn save(base: &str, saved: &SavedAccounts) {
    if write_accounts(base, saved).is_err() {
        crate::diagnostics::record("Could not save account preferences");
    }
}

fn write_accounts(base: &str, saved: &SavedAccounts) -> std::io::Result<()> {
    let Some(path) = account_path(base) else { return Ok(()) };
    write_local_json(&path, saved)
}

pub(crate) fn write_local_json(path: &std::path::Path, data: &impl Serialize) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&temp, serde_json::to_vec_pretty(data)?)?;
    std::fs::rename(temp, path)
}

/// Updates the last active account after authentication succeeds.
pub fn upsert(base: &str, account: Account, remember: bool) {
    let Some(mut saved) = read_accounts_for_update(base) else { return };
    saved.accounts.retain(|a| a.user_id != account.user_id);
    saved.active_user = remember.then_some(account.user_id);
    saved.accounts.insert(0, account);
    save(base, &saved);
}

/// Remembers a saved account after the user successfully signs in with it.
pub(crate) fn activate_account(base: &str, user_id: i64) {
    let Some(mut saved) = read_accounts_for_update(base) else { return };
    if saved.activate(user_id) {
        save(base, &saved);
    }
}

pub fn clear_active(base: &str, user_id: i64) {
    let Some(mut saved) = read_accounts_for_update(base) else { return };
    if saved.active_user == Some(user_id) {
        saved.active_user = None;
        save(base, &saved);
    }
}

pub fn remove(base: &str, user_id: i64) -> Vec<Account> {
    let updated = read_accounts_for_update(base);
    let writable = updated.is_some();
    let mut saved = updated.unwrap_or_else(|| read_accounts(base));
    saved.accounts.retain(|a| a.user_id != user_id);
    if saved.active_user == Some(user_id) {
        saved.active_user = None;
    }
    if writable {
        save(base, &saved);
    }
    if let Some(path) = channel_preferences_path(user_id) {
        let _ = std::fs::remove_file(path);
    }
    delete_refresh(base, user_id);
    saved.accounts
}

fn entry(base: &str, user_id: i64) -> Result<keyring::Entry, keyring::Error> {
    let service = credential_service(base).ok_or(keyring::Error::NoEntry)?;
    keyring::Entry::new(&service, &user_id.to_string())
}

pub(crate) fn startup_path(base: &str, user: i64) -> Option<PathBuf> {
    Some(crate::platform::prefs_dir()?.join(format!("{}-startup-{user}.bin", credential_service(base)?)))
}

fn startup_entry(base: &str, user: i64) -> Option<keyring::Entry> {
    keyring::Entry::new(&format!("{}-startup", credential_service(base)?), &user.to_string()).ok()
}

// Independent of refresh rotation. Never create a new key on a read or when
// the credential backend is unavailable.
pub(crate) fn startup_key(base: &str, user: i64, create: bool) -> Option<[u8; 32]> {
    let _guard = CREDENTIALS.lock().ok()?;
    let entry = startup_entry(base, user)?;
    match entry.get_secret() {
        Ok(bytes) => bytes.try_into().ok(),
        Err(keyring::Error::NoEntry) if create => {
            get_refresh_unlocked(base, user).ok()?;
            let key = rand::random::<[u8; 32]>();
            entry.set_secret(&key).ok()?;
            Some(key)
        }
        _ => None,
    }
}

pub fn set_refresh(base: &str, user_id: i64, token: &str) -> bool {
    let Ok(_guard) = CREDENTIALS.lock() else {
        return false;
    };
    set_refresh_unlocked(base, user_id, token)
}
fn set_refresh_unlocked(base: &str, user_id: i64, token: &str) -> bool {
    match entry(base, user_id).and_then(|entry| entry.set_password(token)) {
        Ok(()) => true,
        Err(keyring::Error::NoEntry) => false,
        Err(_) => {
            crate::diagnostics::record("Could not save the session in the credential manager");
            false
        }
    }
}

pub fn get_refresh(base: &str, user_id: i64) -> Result<String, keyring::Error> {
    let _guard = CREDENTIALS.lock().map_err(|_| keyring::Error::NoEntry)?;
    get_refresh_unlocked(base, user_id)
}
fn get_refresh_unlocked(base: &str, user_id: i64) -> Result<String, keyring::Error> {
    let token = entry(base, user_id)?.get_password()?;
    if token.is_empty() {
        return Err(keyring::Error::NoEntry);
    }
    Ok(token)
}

pub fn delete_refresh(base: &str, user_id: i64) {
    let Ok(_guard) = CREDENTIALS.lock() else {
        return;
    };
    delete_refresh_unlocked(base, user_id);
}
fn delete_refresh_unlocked(base: &str, user_id: i64) {
    if let Some(path) = startup_path(base, user_id) {
        let _ = std::fs::remove_file(path);
    }
    if let Some(entry) = startup_entry(base, user_id) {
        let _ = entry.delete_credential();
    }
    match entry(base, user_id).and_then(|entry| entry.delete_credential()) {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(_) => crate::diagnostics::record("Could not remove the session from the credential manager"),
    }
}

/// Compare-and-replace is atomic with other credential writes in this process.
/// A delayed refresh/logout cannot overwrite or remove a newer login.
pub fn replace_refresh_if_current(base: &str, user: i64, previous: &str, next: &str) -> bool {
    let Ok(_guard) = CREDENTIALS.lock() else {
        return false;
    };
    if get_refresh_unlocked(base, user).ok().as_deref() != Some(previous) {
        return false;
    }
    if set_refresh_unlocked(base, user, next) {
        true
    } else {
        delete_refresh_unlocked(base, user);
        clear_active(base, user);
        false
    }
}
pub fn clear_refresh_if_current(base: &str, user: i64, expected: &str) -> bool {
    let Ok(_guard) = CREDENTIALS.lock() else {
        return false;
    };
    if get_refresh_unlocked(base, user).ok().as_deref() != Some(expected) {
        return false;
    }
    delete_refresh_unlocked(base, user);
    clear_active(base, user);
    true
}

#[cfg(test)]
mod session_tests {
    use super::*;

    #[test]
    fn legacy_accounts_resume_only_the_most_recent_account() {
        let saved = serde_json::from_str::<AccountFile>(
            r#"[
            {"user_id":862023025395264,"username":"recent"},
            {"user_id":770,"username":"older"}
        ]"#,
        )
        .unwrap()
        .into_saved();
        assert_eq!(saved.active_user, Some(862023025395264));
        assert_eq!(saved.accounts.len(), 2);
    }

    #[test]
    fn signed_out_account_file_does_not_resume_another_account() {
        let saved = serde_json::from_str::<AccountFile>(
            r#"{
            "accounts":[{"user_id":770,"username":"saved"}],"active_user":null
        }"#,
        )
        .unwrap()
        .into_saved();
        assert_eq!(saved.active_user, None);
        assert_eq!(saved.accounts.len(), 1);
    }

    #[test]
    fn signing_in_with_a_saved_account_persists_it_for_the_next_launch() {
        let mut saved = serde_json::from_str::<SavedAccounts>(
            r#"{"accounts":[{"user_id":770,"username":"first"},{"user_id":771,"username":"chosen"}],"active_user":null}"#,
        )
        .unwrap();
        assert!(!saved.activate(999));
        assert_eq!(saved.active_user, None);
        assert!(saved.activate(771));

        let persisted = serde_json::to_vec(&saved).unwrap();
        let mut reopened = serde_json::from_slice::<AccountFile>(&persisted).unwrap().into_saved();
        assert_eq!(reopened.active_user, Some(771));
        assert_eq!(reopened.accounts[0].user_id, 771);
        assert_eq!(reopened.accounts[1].user_id, 770);
        assert!(reopened.activate(770));
        assert_eq!(reopened.active_user, Some(770));
    }

    #[test]
    fn debug_accounts_only_allow_http_on_loopback_and_stay_separate() {
        let local = "http://localhost:5000";
        let scope = credential_service_for(local, true).unwrap();
        assert_ne!(scope, SERVICE);
        assert_ne!(scope, credential_service_for("http://localhost:5001", true).unwrap());
        assert_ne!(scope, credential_service_for("https://localhost:5000", true).unwrap());
        for base in [local, "http://127.0.0.1:5000", "http://[::1]:5000"] {
            assert!(credential_service_for(base, true).is_some());
            assert!(credential_service_for(base, false).is_none());
        }
        for base in ["http://localhost.example", "http://192.168.1.10", "http://test@localhost", "http://localhost@other.test", "ws://localhost"] {
            assert!(credential_service_for(base, true).is_none());
        }
    }

    #[test]
    fn credentials_are_scoped_to_the_configured_https_backend() {
        assert_eq!(
            credential_service(crate::api::DEFAULT_BASE_URL).as_deref(),
            Some(SERVICE)
        );
        let staging = credential_service("https://staging.example.test").unwrap();
        assert_ne!(staging, SERVICE);
        assert_ne!(
            credential_service("https://other.example.test").as_deref(),
            Some(staging.as_str())
        );
        assert!(credential_service("http://staging.example.test").is_none());
    }
}
