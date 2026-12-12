use crate::home::HomeView;
use gpui::{Context, Task};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct ForumDraft {
    pub title: String,
    pub content: String,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
struct DraftData {
    messages: HashMap<String, String>,
    forum_posts: HashMap<String, ForumDraft>,
}

#[derive(Default)]
pub(crate) struct Drafts {
    path: Option<PathBuf>,
    data: DraftData,
    revision: u64,
    saved_revision: u64,
    // Serializes disk writes with the final save on sign-out or exit.
    write_revision: Arc<Mutex<u64>>,
    save_task: Option<Task<()>>,
}

struct DraftWrite {
    path: PathBuf,
    data: DraftData,
    revision: u64,
    write_revision: Arc<Mutex<u64>>,
}

impl DraftWrite {
    fn persist(self) -> bool {
        let mut latest = self.write_revision.lock().unwrap_or_else(|error| error.into_inner());
        if *latest > self.revision {
            return true;
        }
        // A failed save can retry this revision, while older snapshots stay superseded.
        *latest = self.revision;
        if crate::store::write_local_json(&self.path, &self.data).is_err() {
            crate::diagnostics::record("Could not save local drafts");
            return false;
        }
        true
    }
}

impl Drafts {
    pub fn load(path: Option<PathBuf>) -> Self {
        let mut path = path;
        let mut data = DraftData::default();
        if let Some(file) = path.as_ref() {
            match std::fs::read(file) {
                Ok(bytes) => match serde_json::from_slice(&bytes) {
                    Ok(saved) => data = saved,
                    Err(_) => {
                        let backup = file.with_extension(format!("corrupt-{:032x}.json", rand::random::<u128>()));
                        if std::fs::rename(file, &backup).is_ok() {
                            crate::diagnostics::record("Preserved unreadable local drafts in a backup");
                        } else {
                            crate::diagnostics::record("Could not back up local drafts; saving is disabled");
                            path = None;
                        }
                    }
                },
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => {
                    crate::diagnostics::record("Could not read local drafts; saving is disabled");
                    path = None;
                }
            }
        }
        Self {
            path,
            data,
            ..Default::default()
        }
    }

    pub fn message(&self, channel: &str) -> &str {
        self.data.messages.get(channel).map(String::as_str).unwrap_or_default()
    }

    pub fn set_message(&mut self, channel: &str, text: &str) {
        let changed = if text.trim().is_empty() {
            self.data.messages.remove(channel).is_some()
        } else if self.message(channel) != text {
            self.data.messages.insert(channel.to_owned(), text.to_owned());
            true
        } else {
            false
        };
        if changed { self.revision += 1; }
    }

    pub fn forum_post(&self, channel: &str) -> Option<&ForumDraft> {
        self.data.forum_posts.get(channel)
    }

    pub fn set_forum_post(&mut self, channel: &str, draft: Option<ForumDraft>) {
        if self.forum_post(channel) == draft.as_ref() {
            return;
        }
        if let Some(draft) = draft {
            self.data.forum_posts.insert(channel.to_owned(), draft);
        } else {
            self.data.forum_posts.remove(channel);
        }
        self.revision += 1;
    }

    fn pending_write(&self) -> Option<DraftWrite> {
        if self.revision == self.saved_revision { return None; }
        Some(DraftWrite {
            path: self.path.clone()?,
            data: self.data.clone(),
            revision: self.revision,
            write_revision: self.write_revision.clone(),
        })
    }

    pub fn flush(&mut self) {
        self.save_task = None;
        if self.pending_write().is_none_or(DraftWrite::persist) {
            self.saved_revision = self.revision;
        }
    }
}

impl HomeView {
    pub(crate) fn queue_draft_save(&mut self, cx: &mut Context<Self>) {
        if self.drafts.path.is_none() || self.drafts.revision == self.drafts.saved_revision || self.drafts.save_task.is_some() {
            return;
        }
        self.drafts.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            let Ok(Some(write)) = this.update(cx, |this, _| this.drafts.pending_write()) else { return };
            let revision = write.revision;
            #[cfg(test)]
            let worker = cx.background_executor().clone();
            let saved = cx.background_executor().spawn(async move {
                #[cfg(test)]
                assert!(!worker.is_main_thread());
                write.persist()
            }).await;
            let _ = this.update(cx, |this, cx| {
                this.drafts.save_task = None;
                if saved {
                    this.drafts.saved_revision = revision;
                }
                // A keystroke may have changed the draft while the write was in flight.
                if this.drafts.revision != revision {
                    this.queue_draft_save(cx);
                }
            });
        }));
    }

    pub(crate) fn set_message_draft(&mut self, channel: &str, text: &str, cx: &mut Context<Self>) {
        self.drafts.set_message(channel, text);
        self.queue_draft_save(cx);
    }

    pub(crate) fn restore_composer_draft(&mut self, cx: &mut Context<Self>) {
        let text = self
            .draft_scope
            .as_deref()
            .map(|channel| self.drafts.message(channel))
            .unwrap_or_default();
        self.composer.update(cx, |input, cx| input.set_text(text, cx));
    }

    pub(crate) fn clear_message_draft(&mut self, channel: &str, cx: &mut Context<Self>) {
        self.composer.update(cx, |input, cx| input.clear(cx));
        self.set_message_draft(channel, "", cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::AppContext as _;

    #[gpui::test]
    fn typing_queues_one_background_draft_save(cx: &mut gpui::TestAppContext) {
        let dir = std::env::temp_dir().join(format!("jubbio-drafts-worker-{:032x}", rand::random::<u128>()));
        let path = dir.join("drafts.json");
        let view = cx.new(|cx| {
            let mut view = HomeView::create(cx, false);
            view.drafts = Drafts::load(Some(path.clone()));
            view
        });
        view.update(cx, |view, cx| {
            for text in ["Mer", "Merha", "Merhaba"] {
                view.set_message_draft("thread", text, cx);
            }
        });
        cx.run_until_parked();
        assert!(!path.exists());
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
        assert_eq!(Drafts::load(Some(path.clone())).message("thread"), "Merhaba");

        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn a_queued_save_cannot_overwrite_the_final_draft() {
        let dir = std::env::temp_dir().join(format!("jubbio-drafts-order-{:032x}", rand::random::<u128>()));
        let path = dir.join("drafts.json");
        let mut drafts = Drafts::load(Some(path.clone()));
        drafts.set_message("thread", "İlk sürüm");
        let queued = drafts.pending_write().unwrap();
        drafts.set_message("thread", "Son sürüm");
        drafts.flush();
        assert!(queued.persist());
        assert_eq!(Drafts::load(Some(path.clone())).message("thread"), "Son sürüm");

        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn legacy_forum_drafts_keep_the_other_channels() {
        let dir = std::env::temp_dir().join(format!("jubbio-drafts-legacy-{:032x}", rand::random::<u128>()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("drafts.json");
        std::fs::write(&path, r#"{"messages":{"dm":"saved"},"forum_posts":{"forum":{"title":"topic"}}}"#).unwrap();
        let mut drafts = Drafts::load(Some(path.clone()));
        assert_eq!(drafts.forum_post("forum").unwrap().content, "");
        drafts.set_message("other", "new draft");
        drafts.flush();
        assert_eq!(Drafts::load(Some(path.clone())).message("dm"), "saved");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_unreadable_draft_path_is_not_replaced() {
        let path = std::env::temp_dir().join(format!("jubbio-drafts-unreadable-{:032x}", rand::random::<u128>()));
        std::fs::create_dir(&path).unwrap();
        let mut drafts = Drafts::load(Some(path.clone()));
        drafts.set_message("dm", "new");
        assert!(drafts.pending_write().is_none());
        drafts.flush();
        assert!(path.is_dir());
        std::fs::remove_dir(path).unwrap();
    }

    #[test]
    fn a_corrupt_draft_file_is_preserved_before_new_saves() {
        let dir = std::env::temp_dir().join(format!("jubbio-drafts-corrupt-{:032x}", rand::random::<u128>()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("drafts.json");
        let original = b"{malformed";
        std::fs::write(&path, original).unwrap();
        let mut drafts = Drafts::load(Some(path.clone()));
        drafts.set_message("dm", "new");
        drafts.flush();
        let backup = std::fs::read_dir(&dir).unwrap().map(|entry| entry.unwrap().path())
            .find(|file| file != &path).unwrap();
        assert_eq!(std::fs::read(backup).unwrap(), original);
        assert_eq!(Drafts::load(Some(path)).message("dm"), "new");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reopens_message_and_forum_drafts_for_their_own_account_only() {
        let dir = std::env::temp_dir().join(format!("jubbio-drafts-test-{:032x}", rand::random::<u128>()));
        let first_path = dir.join("account-1.json");
        let second_path = dir.join("account-2.json");
        let forum = ForumDraft {
            title: "Konu başlığı".into(),
            content: "Gönderilmemiş içerik".into(),
        };

        let mut first = Drafts::load(Some(first_path.clone()));
        first.set_message("dm", "İlk hesap\nİkinci satır");
        first.set_message("thread", "Forum yanıtı");
        first.set_forum_post("forum", Some(forum.clone()));
        first.flush();

        let mut second = Drafts::load(Some(second_path.clone()));
        assert_eq!(second.message("dm"), "");
        assert_eq!(second.forum_post("forum"), None);
        second.set_message("dm", "İkinci hesap");
        second.flush();

        let mut first = Drafts::load(Some(first_path.clone()));
        assert_eq!(first.message("dm"), "İlk hesap\nİkinci satır");
        assert_eq!(first.message("thread"), "Forum yanıtı");
        assert_eq!(first.forum_post("forum"), Some(&forum));
        first.set_message("dm", "");
        first.set_forum_post("forum", None);
        first.flush();

        let first = Drafts::load(Some(first_path.clone()));
        assert_eq!(first.message("dm"), "");
        assert_eq!(first.message("thread"), "Forum yanıtı");
        assert_eq!(first.forum_post("forum"), None);
        assert_eq!(Drafts::load(Some(second_path.clone())).message("dm"), "İkinci hesap");

        std::fs::remove_file(first_path).unwrap();
        std::fs::remove_file(second_path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
