use crate::home::HomeView;
use gpui::{Context, Task};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct ForumDraft {
    pub title: String,
    pub content: String,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct DraftData {
    messages: HashMap<String, String>,
    forum_posts: HashMap<String, ForumDraft>,
}

#[derive(Default)]
pub(crate) struct Drafts {
    path: Option<PathBuf>,
    data: DraftData,
    dirty: bool,
    save_task: Option<Task<()>>,
}

impl Drafts {
    pub fn load(path: Option<PathBuf>) -> Self {
        let data = path
            .as_ref()
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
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
        self.dirty |= changed;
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
        self.dirty = true;
    }

    pub fn flush(&mut self) {
        self.save_task = None;
        if !self.dirty {
            return;
        }
        if let Some(path) = &self.path {
            if crate::store::write_local_json(path, &self.data).is_err() {
                crate::diagnostics::record("Could not save local drafts");
                return;
            }
        }
        self.dirty = false;
    }
}

impl HomeView {
    pub(crate) fn queue_draft_save(&mut self, cx: &mut Context<Self>) {
        if !self.drafts.dirty || self.drafts.save_task.is_some() {
            return;
        }
        self.drafts.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            let _ = this.update(cx, |this, _| this.drafts.flush());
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
