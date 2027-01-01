//! Optional passive direct-message alerts, isolated from the guild chat widget.
mod desktop;
mod policy;
use policy::{Access, Incoming, Key};
pub use policy::{Alerts, Preferences};

use super::view::{c, c_a, ACCENT};
use crate::app_api::{DMParticipant, Message};
use crate::home::HomeView;
use crate::i18n::tr;
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString};
use serde_json::Value;
use std::time::Instant;

impl Preferences {
    pub fn read(overlay: &Value) -> Self {
        Self {
            enabled: overlay["directAlerts"] == true,
            preview: overlay["directPreview"] == true,
            silent_sharing: overlay["directSilentSharing"] == true,
        }
    }

    pub fn changes(self, old: Self, patch: &mut crate::rest::settings_model::OverlaySettingsPatch) {
        for (name, value, was) in [
            ("directAlerts", self.enabled, old.enabled),
            ("directPreview", self.preview, old.preview),
            ("directSilentSharing", self.silent_sharing, old.silent_sharing),
        ] {
            if value != was {
                patch.extensions.insert(name.to_owned(), value.into());
            }
        }
    }
}

fn incoming_time(created: &str) -> Option<i64> {
    let unix = chrono::DateTime::parse_from_rfc3339(created)
        .map(|d| d.timestamp())
        .ok()
        .or_else(|| {
            created
                .parse::<i64>()
                .ok()
                .map(|t| if t > 100_000_000_000 { t / 1000 } else { t })
        })?;
    Some(chrono::Utc::now().timestamp().saturating_sub(unix))
}

impl HomeView {
    fn direct_context(&self, key: Key) -> Option<(Access, &DMParticipant)> {
        let data = self.data()?;
        let channel = key.channel.to_string();
        let dm = data
            .dms
            .iter()
            .find(|item| item.channel_id == channel && !item.is_group)?;
        let peer = dm.participant.as_ref()?;
        let friend = data.friends.iter().find(|f| f.friend_id == peer.user_id);
        let allow_dm = match data.me.allow_direct_messages.as_deref() {
            Some("all" | "everyone") => true,
            Some("friends") | None => friend.is_some(),
            _ => false,
        };
        let settings = &data.me.settings["notifications"];
        let account_enabled = ["enabled", "desktop", "enableDesktop"]
            .iter()
            .all(|k| settings[*k] != false);
        let now = chrono::Utc::now().timestamp();
        let channel_settings = self.stores.channel_notifications.get(&channel);
        let muted = crate::server::mute_state(channel_settings).0
            || !self
                .dm_notification_settings(&channel)
                .allows_message(key.mentioned, now);
        let blocked = peer.is_blocked == Some(true)
            || peer.is_blocked_by == Some(true)
            || peer.is_blocked_by_me == Some(true)
            || peer.is_blocking_me == Some(true)
            || self.stores.blocked_users.contains_key(&peer.user_id.to_string())
            || friend.is_some_and(|f| f.is_blocked || f.is_blocked_by);
        let access = Access {
            owner: data.me.id,
            generation: self.realtime.generation,
            peer: peer.user_id,
            background: !self.overlay_app_active() && !self.overlay.interactive,
            unlocked: desktop::unlocked(),
            allowed: self.overlay.prefs.enabled
                && allow_dm
                && account_enabled
                && peer.is_bot != Some(true)
                && peer
                    .application_id
                    .as_deref()
                    .is_none_or(|id| id.is_empty() || id == "0"),
            muted,
            blocked,
            dnd: self.status == 2,
            sharing: self.voice.screen_active(),
        };
        Some((access, peer))
    }

    /// Called after the ordinary notice policy and receipt deduplication.
    /// Only intercept opted-in, background, known 1:1 DMs. An intercepted
    /// notice never falls through to an unredacted second desktop popup.
    pub(crate) fn overlay_direct_notice(
        &mut self,
        message: &Message,
        raw: &Value,
        mentioned: bool,
        envelope: bool,
        replay: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let prefs = self.overlay.prefs.direct;
        if !self.overlay.prefs.enabled
            || !prefs.enabled
            || self.overlay.interactive
            || self.overlay_app_active()
            || !matches!(message.guild_id.as_str(), "" | "0")
        {
            return false;
        }
        let Some(data) = self.data() else { return false };
        let Some(dm) = data.dms.iter().find(|dm| dm.channel_id == message.channel_id) else {
            return false;
        };
        if dm.is_group {
            return false;
        }
        let sender = message
            .author_id
            .parse::<i64>()
            .ok()
            .or_else(|| message.author.as_ref().map(|a| a.id))
            .unwrap_or_default();
        let key = Key {
            owner: data.me.id,
            generation: self.realtime.generation,
            channel: message.channel_id.parse().unwrap_or_default(),
            message: message.id.parse().unwrap_or_default(),
            sender,
            mentioned,
        };
        let Some((access, peer)) = self.direct_context(key) else {
            return true;
        };
        let name = if peer.display_name.trim().is_empty() {
            &peer.username
        } else {
            &peer.display_name
        };
        let sensitive = message.ephemeral
            || message.deferred
            || message.flags < 0
            || message.deleted_at.is_some()
            || message.expires_at.is_some()
            || message.webhook_id.is_some()
            || message
                .application_id
                .as_deref()
                .is_some_and(|id| !id.is_empty() && id != "0")
            || !matches!(message.message_type.as_str(), "" | "default" | "reply")
            || message.author.as_ref().is_some_and(|a| a.id != sender)
            || raw["suppress_notification"] == true
            || raw["view_once"] == true
            || raw["is_private_photo"] == true
            || raw["is_bot"] == true
            || raw["author"]["is_bot"] == true;
        let name = name.to_owned();
        let incoming = Incoming {
            key,
            name: &name,
            text: &message.content,
            flags: message.flags,
            replay,
            age_seconds: incoming_time(&message.created_at),
            sensitive,
            // Lightweight notification envelopes do not reliably carry flags.
            anonymous: envelope
                || !message.attachments.is_empty()
                || message.forwarded_from.is_some()
                || !message.sticker_items.is_empty()
                || message.poll.is_some(),
        };
        if self.overlay.direct.receive(incoming, prefs, &access, Instant::now()) {
            self.overlay_apply(cx);
            cx.notify();
        }
        true
    }

    pub(crate) fn overlay_sharing_requested(&mut self, cx: &mut Context<Self>) {
        if let Some(engine) = self.voice.screen_submission() {
            self.overlay.direct.sharing_started(self.overlay.prefs.direct, engine);
            cx.notify();
        }
    }

    pub(super) fn overlay_direct_refresh(&mut self) -> bool {
        self.overlay.direct.sharing_report(self.voice.screen_submission());
        let Some(key) = self.overlay.direct.key() else {
            return false;
        };
        let access = self.direct_context(key).map(|(access, _)| access).unwrap_or_default();
        self.overlay
            .direct
            .refresh(self.overlay.prefs.direct, &access, Instant::now())
    }

    pub(super) fn overlay_direct_card(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (access, peer) = self.direct_context(self.overlay.direct.key()?)?;
        let preview = self
            .overlay
            .direct
            .visible(self.overlay.prefs.direct, &access, Instant::now())?;
        // Resolve the picture only for a visible preview. Anonymous alerts must
        // never load an avatar or reveal a fallback initial, even for one frame.
        let details = preview.map(|(name, text)| {
            (
                SharedString::from(name.to_owned()),
                SharedString::from(text.to_owned()),
                peer.avatar_url.clone(),
            )
        });
        Some(self.direct_notice_content(details, cx))
    }

    /// Use the real visibility gate and the same card as the overlay window.
    /// An isolated queue avoids changing actual notifications or desktop state.
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn bench_direct_notice(&mut self, case: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.bench.is_none()
            || !matches!(
                case,
                "overlay" | "overlay-hidden" | "overlay-sharing" | "overlay-silent"
            )
        {
            return None;
        }
        let now = Instant::now();
        let mut alerts = Alerts::default();
        let prefs = Preferences {
            enabled: true,
            preview: case != "overlay-hidden",
            silent_sharing: case == "overlay-silent",
        };
        let access = Access {
            owner: 1,
            peer: 42,
            generation: 1,
            background: true,
            unlocked: true,
            allowed: true,
            sharing: matches!(case, "overlay-sharing" | "overlay-silent"),
            ..Default::default()
        };
        let incoming = Incoming {
            key: Key {
                owner: 1,
                generation: 1,
                channel: 17,
                message: 4,
                sender: 42,
                mentioned: false,
            },
            name: "Deniz",
            text: match crate::i18n::language() {
                "tr" => "Hazırsan bir el daha oynayalım mı?",
                "ar" => "هل نلعب جولة أخرى؟",
                _ => "Ready for another round?",
            },
            flags: 0,
            replay: false,
            age_seconds: Some(0),
            sensitive: false,
            anonymous: false,
        };
        alerts.receive(incoming, prefs, &access, now);
        let details = alerts.visible(prefs, &access, now)?.map(|(name, text)| {
            (
                SharedString::from(name.to_owned()),
                SharedString::from(text.to_owned()),
                None,
            )
        });
        Some(self.direct_notice_content(details, cx))
    }

    fn direct_notice_content(
        &mut self,
        preview: Option<(SharedString, SharedString, Option<String>)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let visible = preview.is_some();
        let (title, body, url) =
            preview.unwrap_or_else(|| (tr("overlay.directNew").into(), tr("overlay.directHidden").into(), None));
        let leading = if visible {
            div()
                .relative()
                .text_color(crate::theme::Theme::text_primary())
                .child(self.avatar(url.as_deref(), &title, 40., 16., cx))
                .child(
                    div()
                        .absolute()
                        .right(px(-2.))
                        .bottom(px(-2.))
                        .size(px(18.))
                        .rounded_full()
                        .bg(c(0x161618))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("icons/solar-chat-round-dots-bold.svg", 13., c(ACCENT))),
                )
        } else {
            div()
                .flex()
                .items_center()
                .justify_center()
                .bg(c_a(ACCENT, 0.11))
                .child(icon(crate::ui::action_icons::REMINDER, 21., c(ACCENT)))
        };
        let label = |text: SharedString, size: f32, color: u32, weight| {
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .font(crate::theme::inter(weight))
                .text_size(px(size))
                .line_height(px(size + 4.))
                .text_color(c(color))
                .when(crate::i18n::rtl(), |d| {
                    if crate::i18n::content_rtl(text.as_ref()) {
                        d.text_right()
                    } else {
                        d.text_left()
                    }
                })
                .child(text)
        };
        div()
            .absolute()
            .debug_selector(move || {
                if visible {
                    "overlay-direct-visible".into()
                } else {
                    "overlay-direct-anonymous".into()
                }
            })
            .when(crate::i18n::rtl(), |d| d.left(px(24.)).flex_row_reverse())
            .when(!crate::i18n::rtl(), |d| d.right(px(24.)))
            .top(px(24.))
            .w(px(328.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(16.))
            .px(px(14.))
            .py(px(12.))
            .bg(c_a(0x161618, 0.97))
            .border_1()
            .border_color(c_a(0xffffff, 0.12))
            .shadow_lg()
            .child(leading.size(px(40.)).flex_none().rounded_full())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .when(crate::i18n::rtl(), |d| d.flex_row_reverse())
                            .items_center()
                            .gap(px(8.))
                            .child(label(title, 14., 0xfafafa, FontWeight::SEMIBOLD).flex_1())
                            .child(label(tr("time.justNow").into(), 11., 0xa1a1aa, FontWeight::NORMAL).flex_none()),
                    )
                    .child(label(body, 13., 0xd4d4d8, FontWeight::NORMAL)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::prefs::Prefs;
    use serde_json::json;

    #[test]
    fn direct_options_patch_only_changed_keys_and_preserve_guild_chat() {
        let mut doc = json!({"overlay":{"enabled":true,"chat":{"enabled":true,"guildId":"11","channelId":"22"}}});
        let original = Prefs::from_settings(&doc);
        assert_eq!(original.direct, Preferences::default());
        let mut changed = original.clone();
        changed.direct.enabled = true;
        changed.direct.silent_sharing = true;
        let patch = serde_json::to_value(changed.patch(&original)).unwrap();
        assert_eq!(patch, json!({"directAlerts":true,"directSilentSharing":true}));
        changed.write_settings(&mut doc);
        let reloaded = Prefs::from_settings(&doc);
        assert_eq!(reloaded.direct, changed.direct);
        assert_eq!(reloaded.chat, original.chat);
        assert_eq!(
            Preferences::read(&json!({"directAlerts":"true","directPreview":1})),
            Preferences::default()
        );
    }
}
