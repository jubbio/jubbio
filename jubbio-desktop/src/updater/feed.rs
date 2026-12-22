//! The update feed: the `latest.yml` family electron-builder publishes next to the installers, read the way
//! `electron-updater` reads it — version, the files with their SHA-512 (base64) and size. The client reads the assets of
//! the newest GitHub release of `jubbio/jubbio` (`releases/latest/download/latest.yml`, `latest-mac.yml`,
//! `latest-linux.yml` and the installer files, all flat in one release), so the Electron build's installers are never
//! offered to it. The feed is signed (`latest.yml.sig`, see `public_key`); a development build can point
//! `JUBBIO_UPDATE_URL` elsewhere.

pub const DEFAULT_BASE: &str = "https://github.com/jubbio/jubbio/releases/latest/download";
const TAG_BASE: &str = "https://github.com/jubbio/jubbio/releases/download";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// The installer to fetch: a path relative to the feed, or an absolute address.
    pub file: String,
    /// SHA-512 of that file, base64 (`electron-updater` checks the same value).
    pub sha512: String,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Mac,
    Linux,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(windows) {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::Mac
        } else {
            Platform::Linux
        }
    }

    /// `latest.yml`, `latest-mac.yml`, `latest-linux.yml`.
    pub fn feed_name(self) -> &'static str {
        match self {
            Platform::Windows => "latest.yml",
            Platform::Mac => "latest-mac.yml",
            Platform::Linux => "latest-linux.yml",
        }
    }

    fn wants(self, file: &str) -> bool {
        let file = file.to_ascii_lowercase();
        match self {
            Platform::Windows => file.ends_with(".exe"),
            // the packages an installed app can replace itself with (the dmg, deb and rpm are for the first install)
            Platform::Mac => file.ends_with(".zip"),
            Platform::Linux => file.ends_with(".appimage"),
        }
    }
}

/// The feed address. Only a development build honours `JUBBIO_UPDATE_URL`: in a release build an
/// environment variable of the user session must not be able to point the updater (which installs
/// and runs what it downloads) at another server.
pub fn base() -> String {
    let named = if cfg!(debug_assertions) { std::env::var("JUBBIO_UPDATE_URL").ok().filter(|value| !value.trim().is_empty()) } else { None };
    named.unwrap_or_else(|| DEFAULT_BASE.to_owned()).trim_end_matches('/').to_owned()
}

/// The Ed25519 public key (base64, 32 bytes) that signs the update feed, built into the program from
/// `update_key.pub`. Create the pair with `node tools/update-sign.cjs keygen` and keep the private key out of
/// the repository (a CI secret). With a key built in, a feed without a valid signature (`latest.yml.sig`)
/// is refused; with the file empty the feed is not signature-checked (the checksum inside it still is).
pub fn public_key() -> Option<&'static str> {
    let key = include_str!("update_key.pub").trim();
    (!key.is_empty()).then_some(key)
}

/// The address of the signature of the feed at `feed_url`.
pub fn signature_url(feed_url: &str) -> String {
    format!("{feed_url}.sig")
}

/// Checks an Ed25519 signature (base64, 64 bytes) of exactly these feed bytes against a base64 public key.
/// `verify_strict` also refuses malleable signatures and weak public keys.
pub fn verify_signature(feed: &[u8], signature: &str, public_key: &str) -> Result<(), String> {
    use base64::Engine as _;
    let decode = |text: &str| base64::engine::general_purpose::STANDARD.decode(text.trim()).map_err(|_| "not base64".to_owned());
    let key: [u8; 32] = decode(public_key)?.try_into().map_err(|_| "the public key is not 32 bytes".to_owned())?;
    let key = ed25519_dalek::VerifyingKey::from_bytes(&key).map_err(|_| "the public key is not valid".to_owned())?;
    let signature = ed25519_dalek::Signature::from_slice(&decode(signature)?).map_err(|_| "the signature is not 64 bytes".to_owned())?;
    key.verify_strict(feed, &signature).map_err(|_| "the signature does not match".to_owned())
}

/// Whether `url` may carry an installer or its feed: `https`, or plain `http` to this machine (tests,
/// a local feed). A downgrade to `http` anywhere else would let anyone on the path swap the file.
pub fn is_secure(url: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url) else { return false };
    match parsed.scheme() {
        "https" => parsed.host_str().is_some_and(|host| !host.is_empty()),
        "http" => matches!(parsed.host_str(), Some("localhost" | "127.0.0.1" | "[::1]" | "::1")),
        _ => false,
    }
}

/// The local file name for a file the feed names: the last path segment (either separator), reduced
/// to letters, digits and `._-`. A feed must never choose a directory (`..\\..\\x.exe`).
pub fn file_name(file: &str) -> String {
    let path = file.split(['?', '#']).next().unwrap_or(file);
    let last = path.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = last.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')).collect();
    let cleaned = cleaned.trim_start_matches('.').to_owned();
    if cleaned.is_empty() { "jubbio-update".to_owned() } else { cleaned }
}

pub fn feed_url(base: &str, platform: Platform) -> String {
    format!("{}/{}", base.trim_end_matches('/'), platform.feed_name())
}

/// Pin the signature and the installer to the release named by the feed.
pub fn release_base(base: &str, version: &str) -> Option<String> {
    if base.trim_end_matches('/') != DEFAULT_BASE {
        return Some(base.to_owned());
    }
    let valid = version.split('.').count() == 3 && version.split('.').all(|part| {
        !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()) && part.parse::<u64>().is_ok()
    });
    valid.then(|| format!("{TAG_BASE}/v{version}"))
}

pub fn release_url(base: &str, release: &Release) -> Option<String> {
    release_base(base, &release.version).map(|base| file_url(&base, &release.file))
}

/// The page of the release, where the person picks the package (deb, rpm, AppImage) themselves.
pub fn release_page(base: &str, version: &str) -> Option<String> {
    if base.trim_end_matches('/') != DEFAULT_BASE {
        return None;
    }
    release_base(base, version).map(|address| address.replacen("/releases/download/", "/releases/tag/", 1))
}

/// The address of a file named by the feed.
pub fn file_url(base: &str, file: &str) -> String {
    if file.starts_with("https://") || file.starts_with("http://") {
        file.to_owned()
    } else {
        format!("{}/{}", base.trim_end_matches('/'), file.trim_start_matches('/'))
    }
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    let quoted = (value.starts_with('\'') && value.ends_with('\'')) || (value.starts_with('"') && value.ends_with('"'));
    if quoted && value.len() >= 2 { value[1..value.len() - 1].to_owned() } else { value.to_owned() }
}

/// Reads the flat shape electron-builder writes (`version`, `files: - url / sha512 / size`, `path`, `sha512`).
pub fn parse(text: &str, platform: Platform) -> Option<Release> {
    parse_for(text, platform, current_arch())
}

/// The architecture label electron-builder puts in the artifact names (`Jubbio-arm64.zip`, `Jubbio-x64.zip`).
pub fn current_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    }
}

/// `parse` for a given architecture: a manifest that lists several (the combined `latest-mac.yml`) gives the file named for it;
/// one without the label gives the first file of the platform.
pub fn parse_for(text: &str, platform: Platform, arch: &str) -> Option<Release> {
    let (mut version, mut path, mut path_sum) = (None, None, None);
    let mut files: Vec<(String, String, u64)> = Vec::new();
    let mut in_files = false;
    for raw in text.lines() {
        let line = raw.trim_end();
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let body = line.trim_start();
        if indent == 0 {
            in_files = false;
            let Some((key, value)) = body.split_once(':') else { continue };
            match key.trim() {
                "version" => version = Some(unquote(value)),
                "path" => path = Some(unquote(value)),
                "sha512" => path_sum = Some(unquote(value)),
                "files" => in_files = true,
                _ => {}
            }
        } else if in_files {
            let item = body.strip_prefix("- ").unwrap_or(body);
            let Some((key, value)) = item.split_once(':') else { continue };
            if body.starts_with("- ") {
                files.push((String::new(), String::new(), 0));
            }
            let Some(last) = files.last_mut() else { continue };
            match key.trim() {
                "url" => last.0 = unquote(value),
                "sha512" => last.1 = unquote(value),
                "size" => last.2 = unquote(value).parse().unwrap_or(0),
                _ => {}
            }
        }
    }
    let version = version.filter(|v| !v.is_empty())?;
    let usable = |entry: &&(String, String, u64)| !entry.0.is_empty() && !entry.1.is_empty() && platform.wants(&entry.0);
    let chosen = files.iter().filter(usable).find(|entry| entry.0.to_ascii_lowercase().contains(arch)).or_else(|| files.iter().find(usable)).cloned().or_else(|| {
        let path = path?;
        let sum = path_sum?;
        platform.wants(&path).then(|| {
            let size = files.iter().find(|(url, _, _)| *url == path).map_or(0, |(_, _, size)| *size);
            (path, sum, size)
        })
    })?;
    Some(Release { version, file: chosen.0, sha512: chosen.1, size: chosen.2 })
}

fn parts(version: &str) -> Vec<u64> {
    let core = version.trim().trim_start_matches('v').split(['-', '+']).next().unwrap_or_default();
    core.split('.').map(|part| part.parse().unwrap_or(0)).collect()
}

/// Whether `candidate` is a newer version than `current` (numeric parts; a pre-release tag is ignored).
pub fn newer(current: &str, candidate: &str) -> bool {
    let (a, b) = (parts(current), parts(candidate));
    for index in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(index).copied().unwrap_or(0), b.get(index).copied().unwrap_or(0));
        if x != y {
            return y > x;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "version: 3.10.0\nfiles:\n  - url: Jubbio-Setup-3.10.0.exe\n    sha512: AbC+/==\n    size: 123456\n  - url: Jubbio-Setup-3.10.0.exe.blockmap\n    sha512: zzz\n    size: 99\npath: Jubbio-Setup-3.10.0.exe\nsha512: AbC+/==\nreleaseDate: '2026-11-28T10:00:00.000Z'\n";

    #[test]
    fn github_assets_are_pinned_to_the_feed_version() {
        let release = parse(SAMPLE, Platform::Windows).unwrap();
        let tagged = release_base(DEFAULT_BASE, &release.version).unwrap();
        assert_eq!(signature_url(&feed_url(&tagged, Platform::Windows)),
            "https://github.com/jubbio/jubbio/releases/download/v3.10.0/latest.yml.sig");
        assert_eq!(release_url(DEFAULT_BASE, &release).unwrap(),
            "https://github.com/jubbio/jubbio/releases/download/v3.10.0/Jubbio-Setup-3.10.0.exe");
        assert_eq!(release_base(DEFAULT_BASE, "1.2/../3"), None);
        assert_eq!(release_page(DEFAULT_BASE, "3.10.0").as_deref(), Some("https://github.com/jubbio/jubbio/releases/tag/v3.10.0"));
        assert_eq!(release_page(DEFAULT_BASE, "1.2/../3"), None);
        assert_eq!(release_page("http://localhost:8080", "3.10.0"), None);
        assert_eq!(release_base("http://localhost:8080", &release.version).as_deref(), Some("http://localhost:8080"));
    }

    #[test]
    fn the_installer_of_the_platform_is_picked_from_the_files() {
        let release = parse(SAMPLE, Platform::Windows).unwrap();
        assert_eq!(release, Release { version: "3.10.0".into(), file: "Jubbio-Setup-3.10.0.exe".into(), sha512: "AbC+/==".into(), size: 123456 });
        assert!(parse(SAMPLE, Platform::Mac).is_none());
    }

    #[test]
    fn a_feed_with_only_path_and_sum_works() {
        let text = "version: '1.2.3'\npath: Jubbio.AppImage\nsha512: xyz\n";
        let release = parse(text, Platform::Linux).unwrap();
        assert_eq!((release.file.as_str(), release.sha512.as_str(), release.size), ("Jubbio.AppImage", "xyz", 0));
        assert!(parse("files:\n  - url: a.exe\n", Platform::Windows).is_none());
    }

    #[test]
    fn a_combined_mac_manifest_gives_the_file_of_the_architecture() {
        let text = "version: 1.2.3
files:
  - url: Jubbio-arm64.zip
    sha512: a
    size: 1
  - url: Jubbio-x64.zip
    sha512: b
    size: 2
  - url: Jubbio-arm64.dmg
    sha512: c
    size: 3
  - url: Jubbio-x64.dmg
    sha512: d
    size: 4
path: Jubbio-arm64.zip
sha512: a
";
        assert_eq!(parse_for(text, Platform::Mac, "arm64").unwrap().file, "Jubbio-arm64.zip");
        let intel = parse_for(text, Platform::Mac, "x64").unwrap();
        assert_eq!((intel.file.as_str(), intel.sha512.as_str(), intel.size), ("Jubbio-x64.zip", "b", 2));
        // an unknown label falls back to the first archive instead of offering nothing
        assert_eq!(parse_for(text, Platform::Mac, "riscv").unwrap().file, "Jubbio-arm64.zip");
    }

    #[test]
    fn versions_compare_numerically() {
        assert!(newer("0.1.0", "0.1.1"));
        assert!(newer("3.9.5", "3.10.0"));
        assert!(!newer("3.10.0", "3.9.5"));
        assert!(!newer("1.0", "1.0.0"));
        assert!(newer("1.0.0-beta", "1.0.1"));
        assert!(!newer("2.0.0", "v2.0.0"));
    }

    #[test]
    fn the_feed_cannot_choose_a_directory_or_a_downgrade() {
        assert_eq!(file_name("..\\..\\Windows\\evil.exe"), "evil.exe");
        assert_eq!(file_name("a/b/../../c.exe?x=1"), "c.exe");
        assert_eq!(file_name("..."), "jubbio-update");
        assert_eq!(file_name("Jubbio Setup (1).exe"), "JubbioSetup1.exe");
        assert!(is_secure("https://cdn.jubbio.com/x.exe"));
        assert!(is_secure("http://127.0.0.1:8080/x.exe"));
        assert!(!is_secure("http://cdn.jubbio.com/x.exe"));
        assert!(!is_secure("file:///C:/x.exe"));
        assert!(!is_secure("ftp://a/x"));
    }

    #[test]
    fn a_signed_feed_is_checked_against_the_built_in_key() {
        use base64::Engine as _;
        use ed25519_dalek::{Signer, SigningKey};
        let encode = |bytes: &[u8]| base64::engine::general_purpose::STANDARD.encode(bytes);
        let signing = SigningKey::from_bytes(&[7u8; 32]);
        let public = encode(signing.verifying_key().as_bytes());
        let other = encode(SigningKey::from_bytes(&[8u8; 32]).verifying_key().as_bytes());
        let signature = encode(&signing.sign(SAMPLE.as_bytes()).to_bytes());
        assert!(verify_signature(SAMPLE.as_bytes(), &signature, &public).is_ok());
        // a changed feed, another key, and damaged input are all refused
        assert!(verify_signature(SAMPLE.replace("3.10.0", "9.9.9").as_bytes(), &signature, &public).is_err());
        assert!(verify_signature(SAMPLE.as_bytes(), &signature, &other).is_err());
        assert!(verify_signature(SAMPLE.as_bytes(), "AAAA", &public).is_err());
        assert!(verify_signature(SAMPLE.as_bytes(), &signature, "AAAA").is_err());
        assert!(verify_signature(SAMPLE.as_bytes(), "not base64!", &public).is_err());
        assert_eq!(signature_url("https://cdn.example/x/latest.yml"), "https://cdn.example/x/latest.yml.sig");
    }

    /// A signature made by `tools/update-sign.cjs` (Node's crypto) is accepted by the client's verifier.
    #[test]
    fn a_signature_from_the_node_tool_verifies() {
        let feed = b"version: 1.2.3
files:
  - url: a.exe
";
        let public = "6kpsY+KcUgq+9VB7Ey7F+ZVHdq6+vnuSQh7qaRRG0iw=";
        let signature = "m1suzWRJeaO3D0RX6zx1QAkSvS3pCxe4e2XqsHTj1k5QPtRteYGlp42UwzJnk6M4zXrGdyEjYCU/DHlo4YkZAw==";
        assert!(verify_signature(feed, signature, public).is_ok());
        assert!(verify_signature(b"version: 9.9.9
", signature, public).is_err());
    }

    #[test]
    fn addresses_join_without_double_slashes() {
        assert_eq!(feed_url("https://cdn.example/x/", Platform::Mac), "https://cdn.example/x/latest-mac.yml");
        assert_eq!(file_url("https://cdn.example/x", "/a.exe"), "https://cdn.example/x/a.exe");
        assert_eq!(file_url("https://cdn.example/x", "https://other/a.exe"), "https://other/a.exe");
    }
}
