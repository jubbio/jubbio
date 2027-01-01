//! Surfaces owned by a message action. Requests are scoped to the account and opening instance.
use crate::{
    app_api::Message,
    home::HomeView,
    input::TextInput,
    theme::Theme,
    ui::icon,
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString, Window};
use serde_json::Value;

#[derive(Default)]
pub(crate) struct State {
    pub(crate) timed: super::suggestions::Pins,
    pub(crate) tools: super::message_tools::State,
    pub(crate) conversation: super::conversation_tools::State,
    pub(crate) poll_refreshes: std::collections::HashMap<String, u64>,
    pub(super) poll_cards: super::poll_card::PollCards,
    pub delete_confirmation: Option<Message>,
    pub(super) bulk: super::bulk_delete::MessageSelection,
    pub composer_retry: std::collections::HashMap<String, std::time::Instant>,
    pub(super) poll_creator: Option<super::poll_creator::PollCreator>,
    pub(super) expiry: super::expiry::State,
    pub(super) autocomplete: super::autocomplete::State,
    pub(super) composer_mention_names: std::collections::HashMap<String, std::collections::HashMap<String, String>>,
    pub(crate) composer_mention_here: bool,
    pub(crate) composer_mention_everyone: bool,
    pub(super) temporary_attachments: Vec<super::composer::TemporaryAttachment>,
    pub(super) code_copy_feedback: std::collections::HashMap<String, gpui::Task<()>>,
    pub downloads: std::collections::HashMap<String, crate::download::ChatDownload>,
    pub(super) poll_details: Option<super::poll_details::PollDetails>,
    pub polls_voting: std::collections::HashMap<String, String>,
    pub composer_sending: std::collections::HashMap<String, Option<std::sync::Arc<std::sync::atomic::AtomicU8>>>,
    pub(crate) pending_receipts: std::collections::HashMap<(String, String), bool>,
    pub(crate) pending_messages: std::collections::HashMap<String, Vec<std::rc::Rc<super::composer::PendingMessage>>>,
    pub(crate) failed_sends: std::collections::HashMap<String, Vec<super::composer::PendingSend>>,
    pub(crate) retrying_failed_sends: std::collections::HashSet<u64>,
    pub(super) attachment_rename: Option<super::composer::RenameAttachment>,
    pub(crate) attachment_names: std::collections::HashMap<(String, std::path::PathBuf), String>,
    pub(super) slash: super::slash::State,
    pub(super) dm_send_denials: std::collections::HashMap<String, bool>,
    pub(super) joining_invites: std::collections::HashSet<String>,
    pub(super) role_members: Option<super::role_members::RoleMembers>,
    /// The compact layout's author name, handed to the message text as its first inline item.
    pub(super) compact_lead: Option<gpui::AnyElement>,
    pub(super) oversized_upload: Option<(String, u64)>,
    pub(super) attachment_preview: Option<(String, usize)>,
    pub(super) crop: Option<super::composer::CropState>,
    pub(super) attachment_preview_closing: Option<std::time::Instant>,
    /// Channels whose attachment preview remains open while its upload runs.
    pub(crate) preview_sends: std::collections::HashSet<String>,
    pub(super) attachment_preview_seen: Option<std::time::Instant>,
    pub(crate) nexus_from_upload: bool,
    /// The Nexus state was created for the settings' Subscription tab, not by opening the Nexus page.
    pub(crate) nexus_embedded: bool,
    pub gif_favorites: crate::chat::gif_favorites::Favorites,
    pub sticker_prefs: super::stickers::Preferences,
    pub sticker_panel: Option<super::stickers::Panel>,
    pub sticker_catalog: Option<super::stickers::Catalog>,
    pub sticker_audio: Option<super::stickers::Playing>,
    pub(super) compact_composer_picker: bool,
    pub emoji_picker: Option<crate::chat::emoji_picker::EmojiPickerState>,
    pub moderation: Option<Moderation>,
    serial: u64,
    pub selection: Selection,
    pub revealed_blocked: std::collections::HashSet<String>,
    pub read_only: bool,
    pub hovered_message: Option<String>,
    pub permission_cache: Option<(String, u64, bool)>,
    pub bookmarks_pending: std::collections::HashSet<String>,
    pub deletes_pending: std::collections::HashSet<String>,
    pub components: crate::chat::components::State,
}
#[derive(Default)]
pub(crate) struct Selection {
    /// Where the selection started: the text's key and the offset in it.
    pub key: String,
    pub anchor: usize,
    /// Where the pointer is now. Empty `head_key`: in the same text as the start; otherwise another message (a selection that
    /// spans messages).
    pub head_key: String,
    pub head: usize,
    /// The text of the start's message.
    pub text: String,
    /// The text of every message drawn while the selection exists (what a selection over several messages is copied from).
    pub texts: std::collections::HashMap<String, String>,
    pub dragging: bool,
}
type End<'a> = (u64, &'a str, usize);
impl Selection {
    pub fn range(&self) -> std::ops::Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }
    pub fn selected(&self) -> &str {
        self.text.get(self.range()).unwrap_or("")
    }
    /// The message id inside a text key (`123` or `123:component:x`).
    pub fn message_id(key: &str) -> Option<u64> {
        key.split(":component:").next()?.parse().ok()
    }
    pub fn head_key(&self) -> &str {
        if self.head_key.is_empty() { &self.key } else { &self.head_key }
    }
    /// The selection reaches into another text than the one it started in.
    pub fn spans_messages(&self) -> bool {
        !self.head_key.is_empty() && self.head_key != self.key
    }
    /// The start and the end of the selection, in the order the messages are in.
    pub fn ends(&self) -> Option<(End<'_>, End<'_>)> {
        let anchor = (Self::message_id(&self.key)?, self.key.as_str(), self.anchor);
        let head = (Self::message_id(self.head_key())?, self.head_key(), self.head);
        Some(if (anchor.0, anchor.1) <= (head.0, head.1) { (anchor, head) } else { (head, anchor) })
    }
    /// What part of the text `key` is selected (offsets in its own text; `usize::MAX` is up to its end).
    pub fn span_for(&self, key: &str) -> Option<std::ops::Range<usize>> {
        if self.key.is_empty() {
            return None;
        }
        if !self.spans_messages() {
            return (key == self.key).then(|| self.range());
        }
        let (start, end) = self.ends()?;
        let id = Self::message_id(key)?;
        if key == start.1 {
            Some(start.2..usize::MAX)
        } else if key == end.1 {
            Some(0..end.2)
        } else if id > start.0 && id < end.0 {
            Some(0..usize::MAX)
        } else {
            None
        }
    }
    /// Whether the message `id` has something selected (any of its texts, or all of it in the middle of a selection).
    pub fn involves(&self, id: &str) -> bool {
        if self.key.is_empty() {
            return false;
        }
        let belongs = |key: &str| crate::chat::message_policy::selection_belongs_to_message(key, id);
        if !self.spans_messages() {
            return belongs(&self.key);
        }
        let Some((start, end)) = self.ends() else { return false };
        belongs(start.1) || belongs(end.1) || id.parse::<u64>().is_ok_and(|id| id > start.0 && id < end.0)
    }
}
pub(crate) struct Moderation {
    instance: u64,
    user: i64,
    guild: String,
    detail: Value,
    loading: bool,
    busy: bool,
    action: Option<String>,
    scroll: gpui::ScrollHandle,
    history: Vec<Message>,
    history_cursor: Option<String>,
    history_busy: bool,
    history_error: bool,
    /// Member sheet (React `ModerationSheet`): data of the caller's row, used while the detail is missing.
    member: ModMember,
    modal: Option<ModModal>,
    clear_confirm: bool,
    clearing: bool,
    timeout_override: Option<bool>,
    mute_busy: bool,
    video_busy: bool,
    stream_busy: bool,
    pending_mute: Option<bool>,
    video_off: bool,
    stream_off: bool,
}

/// What the caller already knows about the member (React's `member` prop of the sheet).
#[derive(Clone, Default)]
pub(crate) struct ModMember {
    pub username: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub is_owner: bool,
    pub is_timed_out: Option<bool>,
    /// (name, colour as a number).
    pub roles: Option<Vec<(String, Option<u32>)>>,
    pub joined_at: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModKind {
    Timeout,
    Ban,
    Kick,
}

/// React `ModerationModal`.
pub(crate) struct ModModal {
    kind: ModKind,
    /// `None` nothing picked, `Some(-1)` permanent.
    selected: Option<i64>,
    custom: bool,
    /// React keeps the custom duration as a string; `None` is the empty string.
    custom_secs: Option<i64>,
    days: Entity<TextInput>,
    hours: Entity<TextInput>,
    minutes: Entity<TextInput>,
    reason: Entity<TextInput>,
    delete_seconds: i64,
}

mod moderation;

impl HomeView {
    pub(crate) fn dismiss_message_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        if self.close_conversation_dialog(cx) { return true; }
        if self.dismiss_shared_pack(cx) { return true; }
        if self.fuel_escape(cx) || self.close_quick_switcher(cx) || self.close_shortcuts(cx) || self.close_folder_modal(cx) || self.close_timeout_modal(cx) || self.close_moderation_dialog(cx) || self.close_changelog(cx) {
            return true;
        }
        if self.close_upload_nexus(cx) || self.dismiss_oversized_upload(cx) {
            return true;
        }
        if self.dismiss_composer_schedule(cx) {
            return true;
        }
        if (self.message_thread_modal_open() && self.close_discussion(cx)) || self.cancel_pin_duration(cx) || self.dismiss_poll_creator(cx) {
            return true;
        }
        if self.dismiss_poll_details(cx) {
            return true;
        }
        if self.dismiss_expiry(cx) {
            return true;
        }
        if self.dismiss_attachment_rename(cx) {
            return true;
        }
        if self.close_attachment_preview(cx) {
            return true;
        }
        if self.close_chat_role_members(cx) {
            return true;
        }
        if self.message_ui.delete_confirmation.take().is_some() {
            cx.notify();
            return true;
        }
        if self.dismiss_component_modal(cx) {
            return true;
        }
        if self.message_ui.components.popup.take().is_some() {
            cx.notify();
            return true;
        }
        if self.message_ui.emoji_picker.is_some() && self.close_sticker_dialog(false, cx) { return true; }
        if self.message_ui.emoji_picker.take().is_some() {
            cx.notify();
            return true;
        }
        if let Some(state) = self.message_ui.moderation.as_mut() {
            if state.modal.is_some() {
                state.modal = None;
                cx.notify();
                return true;
            }
            if state.clear_confirm {
                if !state.clearing {
                    state.clear_confirm = false;
                    cx.notify();
                }
                return true;
            }
            if !state.busy {
                if state.action.take().is_none() {
                    self.message_ui.moderation = None;
                }
                cx.notify();
            }
            return true;
        }
        self.dismiss_message_selection(cx)
            || (self.reply.is_none() && self.editing.is_none() && !self.message_pins.open
                // Escape belongs to the thread only while the thread is in use.
                && self.thread_split().is_none_or(|(_, thread)| self.open_scope().is_some_and(|(_, open)| open == thread))
                && self.close_discussion(cx))
    }

    pub(crate) fn message_overlay_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.conversation_dialog(window, cx)
            .or_else(|| self.bulk_delete_layer(cx))
            .or_else(|| self.message_delete_layer(cx))
            .or_else(|| self.oversized_upload_layer(cx))
            .or_else(|| self.upload_nexus_layer(window, cx))
            .or_else(|| self.composer_schedule_layer(window, cx))
            .or_else(|| self.pin_duration_dialog(cx))
            .or_else(|| self.discussion_layer(cx))
            .or_else(|| self.poll_creator_layer(window, cx))
            .or_else(|| self.poll_details_layer(cx))
            .or_else(|| self.expiry_layer(window, cx))
            .or_else(|| self.attachment_rename_layer(cx))
            .or_else(|| self.attachment_preview_layer(window, cx))
            .or_else(|| self.chat_role_members_layer(cx))
            .or_else(|| self.message_component_modal(window, cx))
            .or_else(|| self.message_component_popup(cx))
            .or_else(|| self.shared_pack_dialog(window, cx))
            .or_else(|| self.emoji_picker_layer(window, cx))
            .or_else(|| self.message_moderation_layer(window, cx))
    }

    fn message_delete_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::i18n::tr;
        let message = self.message_ui.delete_confirmation.clone()?;
        let dismiss = cx.entity();
        Some(crate::ui::ConfirmDialog::new("message-delete", tr("chat.deleteTitle"))
            .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
            .subtitle(tr("chat.deleteIrreversible"))
            .description(tr("chat.deleteConfirmDesc"))
            .body(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("chat.deleteShiftHint")))
            .danger()
            .confirm_label(tr("common.delete"))
            .on_dismiss(move |_, cx| dismiss.update(cx, |this, cx| {
                this.message_ui.delete_confirmation = None;
                cx.notify();
            }))
            .on_cancel(cx.listener(|this, _, _, cx| {
                this.message_ui.delete_confirmation = None;
                cx.notify();
            }))
            .on_confirm(cx.listener(move |this, _, _, cx| {
                this.message_ui.delete_confirmation = None;
                if this.open_scope().is_some_and(|(guild, channel)| {
                    channel == message.channel_id && guild.unwrap_or_default() == message.guild_id
                }) && this.message_can_delete(&message) {
                    this.delete_message(message.id.clone(), cx);
                }
                cx.notify();
            }))
            .into_any_element())
    }
}

#[cfg(test)]
mod selection_tests {
    use super::Selection;

    fn across() -> Selection {
        Selection { key: "20".into(), anchor: 3, head_key: "40".into(), head: 5, ..Default::default() }
    }

    #[test]
    fn a_selection_over_several_messages_covers_the_middle_ones_whole() {
        let selection = across();
        assert_eq!(selection.span_for("20"), Some(3..usize::MAX));
        assert_eq!(selection.span_for("30"), Some(0..usize::MAX));
        assert_eq!(selection.span_for("40"), Some(0..5));
        assert_eq!(selection.span_for("10"), None);
        assert_eq!(selection.span_for("50"), None);
    }

    #[test]
    fn dragging_upwards_selects_the_same_messages() {
        let selection = Selection { key: "40".into(), anchor: 5, head_key: "20".into(), head: 3, ..Default::default() };
        assert_eq!(selection.span_for("20"), Some(3..usize::MAX));
        assert_eq!(selection.span_for("30"), Some(0..usize::MAX));
        assert_eq!(selection.span_for("40"), Some(0..5));
    }

    #[test]
    fn a_selection_inside_one_message_stays_inside_it() {
        let selection = Selection { key: "20".into(), anchor: 4, head: 1, ..Default::default() };
        assert_eq!(selection.span_for("20"), Some(1..4));
        assert_eq!(selection.span_for("21"), None);
        assert!(selection.involves("20") && !selection.involves("21"));
    }

    #[test]
    fn the_message_menu_knows_which_messages_are_part_of_the_selection() {
        let selection = across();
        assert!(selection.involves("20") && selection.involves("30") && selection.involves("40"));
        assert!(!selection.involves("10") && !selection.involves("50"));
        assert!(Selection { key: "20:component:a".into(), ..Default::default() }.involves("20"));
    }
}
