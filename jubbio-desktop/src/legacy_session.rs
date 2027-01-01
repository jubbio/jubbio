//! One-time import of the signed-in accounts of the Electron app, so that people who update from it to this client are not
//! asked to sign in again (on Windows `packaging/windows/installer.nsi` replaces the Electron app in place; on macOS the
//! Electron updater swaps in this client's bundle; on Linux it swaps in the AppImage).
//!
//! The Electron app keeps its refresh tokens in `secure-storage.enc` in its user data directory (`jubbio-client`), written by
//! `safeStorage`, i.e. Chromium's `os_crypt`; inside is a JSON object with the keys `refresh_token` (the active account) and
//! `refresh_token_account_<user id>` (every saved account). What wraps it depends on the system:
//!
//! * Windows: `Local State` holds an AES-256 key wrapped by DPAPI; the file is `v10` + 12-byte nonce + ciphertext + 16-byte
//!   GCM tag. (Checked against a real file.)
//! * macOS: the key is derived (PBKDF2-HMAC-SHA1, salt `saltysalt`, 1003 rounds, 16 bytes) from the password in the login
//!   keychain item "<name> Safe Storage"; the file is `v10` + AES-128-CBC with an IV of 16 spaces. (From Chromium's source;
//!   not run on a Mac.)
//! * Linux: the same cipher with 1 round; the password comes from the Secret Service (`application` = the app's name) for
//!   `v11` files and is the fixed string `peanuts` for `v10` files, written when no keyring was available. (From Chromium's
//!   source; not run on Linux. KWallet is not read.)
//!
//! Each token is exchanged for a fresh session and stored exactly as a normal sign-in would (credential store +
//! `accounts.json`); the active account is imported last so that it stays the active one. The import runs once: a marker file
//! is written when it finished (also when there was nothing to import or every token was rejected), it never runs when this
//! client already has an account, and an interrupted import (the network went away) goes on at the next start, up to a few
//! tries. Whatever cannot be read simply leaves the person at the normal sign-in screen.
use serde_json::Value;
use std::path::PathBuf;

const ACTIVE: &str = "refresh_token";
const ACCOUNT_PREFIX: &str = "refresh_token_account_";

/// The names Electron's package may have registered its key and data under: the `package.json` name, then the product name.
#[cfg(any(target_os = "macos", target_os = "linux"))]
const NAMES: [&str; 2] = ["jubbio-client", "Jubbio"];

/// The Electron app's user data directory (its `package.json` name, not the product name).
pub(crate) fn electron_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("jubbio-client"))
    }
    #[cfg(target_os = "macos")]
    {
        Some(crate::platform::home()?.join("Library/Application Support/jubbio-client"))
    }
    #[cfg(target_os = "linux")]
    {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| crate::platform::home().map(|home| home.join(".config")))?;
        Some(base.join("jubbio-client"))
    }
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

/// Imports the Electron app's accounts when this is the first start after the update. Blocks on the network, so it
/// belongs on the startup background thread.
pub fn import_once() {
    // Electron's credentials and one-time import marker belong to the default
    // gateway. A local debug account must never import or consume either.
    if crate::api::base_url() != crate::api::DEFAULT_BASE_URL {
        return;
    }
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    flow::import();
}

/// The tokens of a decrypted `secure-storage.enc`, in the order they should be imported: saved accounts by user id,
/// then the active token last (a token that is also a saved account's is imported once, at the active position).
fn ordered_tokens(plain: &[u8]) -> Vec<String> {
    let Ok(Value::Object(map)) = serde_json::from_slice::<Value>(plain) else {
        return Vec::new();
    };
    let text = |key: &str| map.get(key).and_then(Value::as_str).filter(|token| !token.is_empty());
    let active = text(ACTIVE);
    let mut accounts: Vec<(&str, &str)> = map
        .keys()
        .filter(|key| key.starts_with(ACCOUNT_PREFIX))
        .filter_map(|key| Some((key.as_str(), text(key)?)))
        .collect();
    accounts.sort();
    let mut tokens: Vec<String> = Vec::new();
    for (_, token) in accounts {
        if Some(token) != active && !tokens.iter().any(|known| known == token) {
            tokens.push(token.to_owned());
        }
    }
    tokens.extend(active.map(str::to_owned));
    tokens
}

/// Windows: `v10` + nonce(12) + ciphertext + tag(16), AES-256-GCM without associated data.
#[allow(dead_code)]
fn decrypt_gcm(file: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::{
        aead::{Aead, KeyInit, Payload},
        Aes256Gcm, Nonce,
    };
    if file.len() < 3 + 12 + 16 || &file[..3] != b"v10" {
        return None;
    }
    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    cipher
        .decrypt(Nonce::from_slice(&file[3..15]), Payload { msg: &file[15..], aad: b"" })
        .ok()
}

/// macOS and Linux: Chromium's key from a password (PBKDF2-HMAC-SHA1, salt `saltysalt`, 16 bytes).
#[allow(dead_code)]
fn chromium_key(password: &[u8], rounds: u32) -> [u8; 16] {
    let mut key = [0u8; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, b"saltysalt", rounds, &mut key);
    key
}

/// macOS and Linux: `v10` or `v11` + AES-128-CBC with PKCS#7 padding and an IV of 16 spaces.
#[allow(dead_code)]
fn decrypt_cbc(file: &[u8], key: &[u8; 16]) -> Option<Vec<u8>> {
    use cbc::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
    let body = file.strip_prefix(b"v10").or_else(|| file.strip_prefix(b"v11"))?;
    let mut buffer = body.to_vec();
    let length = cbc::Decryptor::<aes_gcm::aes::Aes128>::new_from_slices(key, &[b' '; 16])
        .ok()?
        .decrypt_padded_mut::<Pkcs7>(&mut buffer)
        .ok()?
        .len();
    buffer.truncate(length);
    Some(buffer)
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod flow {
    use super::*;
    use crate::{api::Api, session, session_refresh, store};
    use std::path::Path;

    enum Outcome {
        Imported,
        Rejected,
        /// Network or server trouble: try again at the next start.
        Retry,
    }

    /// Starts that may end in trouble on the network before the import gives up: a token that an earlier, interrupted run
    /// already used up can look like a temporary error, and must not make every start ask again forever.
    const MAX_ATTEMPTS: u32 = 5;

    fn marker() -> Option<PathBuf> {
        Some(crate::platform::data_dir()?.join("electron-import-done"))
    }

    /// Present while an import is unfinished; holds the number of starts that tried it.
    fn pending() -> Option<PathBuf> {
        Some(crate::platform::data_dir()?.join("electron-import-pending"))
    }

    fn finish(marker: &Path, pending: &Path) {
        if let Some(dir) = marker.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(marker, b"1");
        let _ = std::fs::remove_file(pending);
    }

    /// The credential store slot (no real account has id 0) that keeps the token a refresh handed out until `me`
    /// has worked, as "fingerprint of the Electron token", a newline, and the new token.
    const PENDING_SLOT: i64 = 0;

    fn fingerprint(token: &str) -> String {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(token.as_bytes()))
    }

    fn pending_token(api: &Api, original: &str) -> Option<String> {
        let saved = store::get_refresh(&api.base, PENDING_SLOT).ok()?;
        let (print, next) = saved.split_once('\n')?;
        (print == fingerprint(original) && !next.is_empty()).then(|| next.to_owned())
    }

    fn import_token(api: &Api, original: &str) -> Outcome {
        // An earlier start may already have spent the Electron token; its replacement is what counts then.
        let resumed = pending_token(api, original);
        let token = resumed.as_deref().unwrap_or(original);
        let mut auth = match api.refresh(token) {
            Ok(auth) => auth,
            Err(error) if session_refresh::rejected_refresh(&error) => {
                store::delete_refresh(&api.base, PENDING_SLOT);
                return Outcome::Rejected;
            }
            Err(_) => return Outcome::Retry,
        };
        let next = auth.refresh_token.clone().filter(|value| !value.is_empty());
        let me = (0..3).find_map(|attempt| {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_millis(700));
            }
            match api.me(&auth.access_token) {
                Ok(me) => Some(Ok(me)),
                Err(error) if session_refresh::rejected_refresh(&error) => Some(Err(error)),
                Err(_) => None,
            }
        });
        let me = match me {
            Some(Ok(me)) => me,
            Some(Err(_)) => {
                store::delete_refresh(&api.base, PENDING_SLOT);
                return Outcome::Rejected;
            }
            None => {
                // The refresh used the token up: keep what it returned for the next start.
                if let Some(next) = &next {
                    store::set_refresh(&api.base, PENDING_SLOT, &format!("{}\n{next}", fingerprint(original)));
                }
                return Outcome::Retry;
            }
        };
        store::delete_refresh(&api.base, PENDING_SLOT);
        // The server rotates the token; if it ever does not, the old one stays valid.
        if auth.refresh_token.as_deref().is_none_or(str::is_empty) {
            auth.refresh_token = Some(token.to_owned());
        }
        let _ = session::from_auth(api.clone(), auth, &me, "");
        Outcome::Imported
    }

    pub(super) fn import() {
        let (Some(marker), Some(pending), Some(dir)) = (marker(), pending(), electron_dir()) else {
            return;
        };
        if marker.exists() {
            return;
        }
        // An unfinished import (some accounts in, a later one hit the network) goes on even though the store is no
        // longer empty; otherwise a store that is not empty means this client already has its own account.
        let attempts = std::fs::read_to_string(&pending)
            .ok()
            .map(|text| text.trim().parse::<u32>().unwrap_or(MAX_ATTEMPTS));
        if attempts.is_none() && !store::load(&crate::api::base_url()).is_empty() {
            return;
        }
        if !dir.join("secure-storage.enc").is_file() {
            finish(&marker, &pending);
            return;
        }
        let tokens = native::read_tokens(&dir);
        if !tokens.is_empty() {
            let attempt = attempts.unwrap_or(0) + 1;
            if attempt > MAX_ATTEMPTS {
                finish(&marker, &pending);
                return;
            }
            if let Some(parent) = pending.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&pending, attempt.to_string());
            let Ok(api) = Api::new() else { return };
            for token in &tokens {
                if matches!(import_token(&api, token), Outcome::Retry) {
                    return;
                }
            }
        }
        finish(&marker, &pending);
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use std::path::Path;
    use zeroize::Zeroizing;

    /// Unwraps a DPAPI blob for the current user.
    pub(super) fn unprotect(blob: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        use windows_sys::Win32::{
            Foundation::LocalFree,
            Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB},
        };
        let input = CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(blob.len()).ok()?,
            pbData: blob.as_ptr().cast_mut(),
        };
        let mut output = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        // SAFETY: `input` points into `blob`, which outlives the call; the output buffer is allocated by the system,
        // copied and freed below.
        unsafe {
            let ok = CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                &mut output,
            );
            if ok == 0 || output.pbData.is_null() {
                return None;
            }
            let bytes = Zeroizing::new(std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec());
            std::ptr::write_bytes(output.pbData, 0, output.cbData as usize);
            LocalFree(output.pbData.cast());
            Some(bytes)
        }
    }

    /// The AES key of Chromium's `os_crypt` out of a `Local State` file.
    fn os_crypt_key(local_state: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        let state: Value = serde_json::from_slice(local_state).ok()?;
        let wrapped = STANDARD.decode(state["os_crypt"]["encrypted_key"].as_str()?).ok()?;
        let blob = wrapped.strip_prefix(b"DPAPI")?;
        unprotect(blob).filter(|key| key.len() == 32)
    }

    pub(super) fn read_tokens(dir: &Path) -> Vec<String> {
        let key = std::fs::read(dir.join("Local State")).ok().and_then(|state| os_crypt_key(&state));
        let file = std::fs::read(dir.join("secure-storage.enc")).ok();
        match (key, file) {
            (Some(key), Some(file)) => decrypt_gcm(&file, &key)
                .map(|plain| ordered_tokens(&Zeroizing::new(plain)))
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::*;
    use std::path::Path;
    use zeroize::Zeroizing;

    /// Chromium keeps the key of `safeStorage` in the login keychain as the generic password "<name> Safe Storage" of the
    /// account "<name>". The keychain may ask the person once whether this app may read it.
    pub(super) fn read_tokens(dir: &Path) -> Vec<String> {
        let Ok(file) = std::fs::read(dir.join("secure-storage.enc")) else {
            return Vec::new();
        };
        for name in NAMES {
            let Ok(entry) = keyring::Entry::new(&format!("{name} Safe Storage"), name) else {
                continue;
            };
            let Ok(password) = entry.get_password() else { continue };
            let password = Zeroizing::new(password);
            if let Some(plain) = decrypt_cbc(&file, &chromium_key(password.as_bytes(), 1003)) {
                return ordered_tokens(&Zeroizing::new(plain));
            }
        }
        Vec::new()
    }
}

#[cfg(target_os = "linux")]
mod native {
    use super::*;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use zeroize::Zeroizing;

    /// The password Chromium stored in the Secret Service (GNOME Keyring, KeePassXC, …) for this application name.
    fn secret_service_password(application: &str) -> Option<Zeroizing<Vec<u8>>> {
        let output = Command::new("/usr/bin/secret-tool")
            .args(["lookup", "application", application])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let password = Zeroizing::new(output.stdout);
        (output.status.success() && !password.is_empty()).then_some(password)
    }

    pub(super) fn read_tokens(dir: &Path) -> Vec<String> {
        let Ok(file) = std::fs::read(dir.join("secure-storage.enc")) else {
            return Vec::new();
        };
        // `v10`: no keyring was available, the key comes from a fixed password. `v11`: the keyring's password.
        let mut keys: Vec<[u8; 16]> = Vec::new();
        if file.starts_with(b"v10") {
            keys.push(chromium_key(b"peanuts", 1));
        } else if file.starts_with(b"v11") {
            keys.extend(NAMES.iter().filter_map(|name| secret_service_password(name)).map(|password| chromium_key(&password, 1)));
        }
        keys.iter()
            .find_map(|key| decrypt_cbc(&file, key))
            .map(|plain| ordered_tokens(&Zeroizing::new(plain)))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes_gcm::{
        aead::{Aead, KeyInit, Payload},
        Aes256Gcm, Nonce,
    };
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    use serde_json::json;

    fn seal(key: &[u8; 32], nonce: [u8; 12], plain: &[u8]) -> Vec<u8> {
        let cipher = Aes256Gcm::new_from_slice(key).unwrap();
        let mut out = b"v10".to_vec();
        out.extend(nonce);
        out.extend(cipher.encrypt(Nonce::from_slice(&nonce), Payload { msg: plain, aad: b"" }).unwrap());
        out
    }

    #[test]
    fn decrypts_the_windows_layout_and_rejects_everything_else() {
        let key = [7u8; 32];
        let file = seal(&key, [1; 12], b"{\"a\":\"b\"}");
        assert_eq!(decrypt_gcm(&file, &key).as_deref(), Some(&b"{\"a\":\"b\"}"[..]));
        assert!(decrypt_gcm(&file, &[8u8; 32]).is_none());
        let mut tampered = file.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(decrypt_gcm(&tampered, &key).is_none());
        let mut other_version = file.clone();
        other_version[2] = b'1';
        assert!(decrypt_gcm(&other_version, &key).is_none());
        assert!(decrypt_gcm(b"v10", &key).is_none());
        assert!(decrypt_gcm(&file, &key[..16]).is_none());
    }

    // Files written with Node's crypto, which implements the same scheme Chromium's os_crypt uses on these systems:
    // pbkdf2Sync(password, 'saltysalt', rounds, 16, 'sha1'), aes-128-cbc, IV of 16 spaces.
    const PLAIN: &str = r#"{"refresh_token":"tok-b","refresh_token_account_7":"tok-a"}"#;
    const MAC: &str = "djEw/iHf0LUz7Kwq5JQr9C1V3eSsV5UxfSHQC5IQEDaXyQPe3xrxao2VrY8dgW/SpUNo+IM4TZVDrj7RAOYKYDy8Iw==";
    const LINUX_V11: &str = "djExCG4p56J+Eft9Jlujxw5ufq9dfW52If4By5eRKupyfz+1GvYpIiHo4wTqsgSO2gtyD/GcIbB3iyBBg36iQ11Y6g==";
    const LINUX_V10: &str = "djEwJTEFaaadLRg2lPRlV4RkqMnT38I39FHZIisUSSwhfGr06imEWR6Usj8hNwyE8f23ZPqEmS+RbTVaNHU5Jcq40g==";

    #[test]
    fn decrypts_what_macos_and_linux_chromium_writes() {
        let mac = STANDARD.decode(MAC).unwrap();
        let plain = decrypt_cbc(&mac, &chromium_key(b"test-keychain-password", 1003)).unwrap();
        assert_eq!(plain, PLAIN.as_bytes());
        assert_eq!(ordered_tokens(&plain), ["tok-a", "tok-b"]);

        let v11 = STANDARD.decode(LINUX_V11).unwrap();
        assert_eq!(decrypt_cbc(&v11, &chromium_key(b"test-secret-service-password", 1)).unwrap(), PLAIN.as_bytes());
        let v10 = STANDARD.decode(LINUX_V10).unwrap();
        assert_eq!(decrypt_cbc(&v10, &chromium_key(b"peanuts", 1)).unwrap(), PLAIN.as_bytes());
    }

    #[test]
    fn a_wrong_password_or_a_damaged_file_gives_nothing() {
        let mac = STANDARD.decode(MAC).unwrap();
        // A wrong key almost always breaks the padding; a decryption that happens to pass it must still not parse as tokens.
        let wrong = decrypt_cbc(&mac, &chromium_key(b"another password", 1003));
        assert!(wrong.is_none_or(|plain| ordered_tokens(&plain).is_empty()));
        assert!(decrypt_cbc(&mac[..mac.len() - 1], &chromium_key(b"test-keychain-password", 1003)).is_none());
        assert!(decrypt_cbc(b"v12abcdefghijklmnop", &[0; 16]).is_none());
        assert!(decrypt_cbc(b"v10", &[0; 16]).is_none());
    }

    #[test]
    fn active_token_comes_last_and_nothing_repeats() {
        let plain = json!({
            "refresh_token": "tok-145",
            "refresh_token_account_145": "tok-145",
            "refresh_token_account_1": "tok-1",
            "refresh_token_account_2": "",
            "unrelated": "x",
        })
        .to_string();
        assert_eq!(ordered_tokens(plain.as_bytes()), ["tok-1", "tok-145"]);
        let only_active = json!({ "refresh_token": "t" }).to_string();
        assert_eq!(ordered_tokens(only_active.as_bytes()), ["t"]);
        assert!(ordered_tokens(b"[]").is_empty());
        assert!(ordered_tokens(b"not json").is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_blob_of_this_user_unwraps() {
        use windows_sys::Win32::{
            Foundation::LocalFree,
            Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB},
        };
        let secret = [9u8; 32];
        let input = CRYPT_INTEGER_BLOB { cbData: 32, pbData: secret.as_ptr().cast_mut() };
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let blob = unsafe {
            assert_ne!(
                CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut output),
                0
            );
            let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
            LocalFree(output.pbData.cast());
            bytes
        };
        assert_eq!(native::unprotect(&blob).as_deref().map(Vec::as_slice), Some(&secret[..]));
        assert!(native::unprotect(&blob[..blob.len() - 4]).is_none());
    }

    /// Reads this machine's real Electron data without printing anything: `cargo test legacy_real -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn legacy_real_electron_storage_decrypts() {
        let dir = electron_dir().unwrap();
        let tokens = native::read_tokens(&dir);
        assert!(!tokens.is_empty(), "no token could be read from {}", dir.display());
        assert!(tokens.iter().all(|token| token.len() > 8));
    }
}
