//! Remember the prompt choice per local account, never an age or an access grant.
use std::{collections::HashSet, fs, path::PathBuf};

#[derive(Default)]
pub(super) struct Remembered {
    path: Option<PathBuf>,
    channels: HashSet<(String, String)>,
}

impl Remembered {
    pub(super) fn load(account: i64) -> Self {
        Self::from_dir(account, crate::platform::prefs_dir())
    }

    fn from_dir(account: i64, dir: Option<PathBuf>) -> Self {
        let path = dir.filter(|_| account > 0).map(|dir| dir.join(format!("channel-prompts-{account}.json")));
        let channels = path.as_ref().and_then(|path| fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        Self { path, channels }
    }

    pub(super) fn contains(&self, guild: &str, channel: &str) -> bool {
        self.channels.contains(&(guild.to_owned(), channel.to_owned()))
    }

    pub(super) fn remember(&mut self, key: (String, String)) {
        if !self.channels.insert(key) { return; }
        let Some(path) = self.path.as_ref() else { return };
        if let (Some(parent), Ok(bytes)) = (path.parent(), serde_json::to_vec(&self.channels)) {
            if fs::create_dir_all(parent).is_ok() {
                let _ = fs::write(path, bytes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn age_preference_survives_restart_only_for_the_same_account_guild_and_channel() {
        let dir = std::env::temp_dir().join(format!("jubbio-age-pref-{}", std::process::id()));
        let load = |user| Remembered::from_dir(user, Some(dir.clone()));
        let mut first = load(7);
        first.remember(("9".into(), "10".into()));
        let second = load(7);
        assert!(second.contains("9", "10"));
        assert!(!second.contains("9", "11"));
        assert!(!second.contains("8", "10"));
        assert!(!load(8).contains("9", "10"));
        let file = second.path.unwrap();
        fs::write(&file, b"invalid").unwrap();
        assert!(!load(7).contains("9", "10"));
        fs::remove_file(file).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
