//! The report (şikayet) dialog (`components/shared/ReportDialog.tsx`, used by
//! `components/app/ReportMessageDialog.tsx` and `ReportUserDialog.tsx`): a generic modal with a
//! title + subtitle, a list of reason options (icon + title + description, one selectable at a
//! time), an optional free-text description (required only for the "other" reason), and a danger
//! "Gönder" button. Submit calls the matching REST endpoint; a throw shows the inline error and
//! keeps the dialog open, success closes it.
//!
//! Visual target is React's ReportDialog (the inset rounded reason list with per-row check chip,
//! the textarea with the char counter, the red submit button); dialog shell reuses the plain
//! `Dialog` layer pattern of `create_group.rs` / `start_chat.rs` / `link_warning.rs`.
use crate::app_api::AppApi;
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::developer::{report_application, ItemAppReportReason, ReportApplicationPayload};
use crate::rest::report::{report_message, report_user, ItemReportReason, ReportMessagePayload, ReportUserPayload};
use crate::theme::{alpha, Theme};
use crate::ui::dialog::{dialog_description, dialog_title, Dialog};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, MouseButton, SharedString};

const MAX_DESCRIPTION_LEN: usize = 1000;

/// Which report this dialog submits.
#[derive(Clone)]
pub enum ReportTarget {
    Guild { guild_id: String, name: String },
    /// Report a message: message id, reported author id, optional guild / channel context.
    Message {
        message_id: String,
        reported_user_id: String,
        guild_id: Option<String>,
        channel_id: Option<String>,
    },
    /// Report a user: user id, optional guild context, display name for the title.
    User {
        user_id: String,
        username: String,
        guild_id: Option<String>,
    },
    /// Report a voice channel (React `ReportVoiceDialog`): the channel id.
    Voice { channel_id: String },
    /// Report a store application (React `ReportAppDialog`): app id + name for the title.
    App {
        app_id: String,
        app_name: String,
    },
}

/// Open/close + transient UI state of the report dialog.
pub struct ReportState {
    pub target: ReportTarget,
    /// The selected reason, `None` until the user picks one (React `selectedReason`). Used for the
    /// Message / User targets.
    pub reason: Option<ItemReportReason>,
    /// The selected reason for the App target (React `ReportAppDialog` has its own reason set).
    pub app_reason: Option<ItemAppReportReason>,
    guild_reason: Option<crate::rest::types::discovery::ItemGuildReportReason>,
    /// The free-text description field.
    pub description: Entity<TextInput>,
    /// Mirror of the description text, kept in sync on each edit (for the counter + can-submit).
    pub description_text: String,
    pub loading: bool,
    /// The last submit threw (React `failed`): show the inline error, keep the dialog open.
    pub failed: bool,
    /// Scroll handle for the middle (reason list + description) area, so a tall dialog does not
    /// overflow the screen (React's `flex-1 min-h-0 overflow-y-auto` middle region).
    pub scroll: gpui::ScrollHandle,
}

impl ReportState {
    pub fn new(target: ReportTarget, cx: &mut Context<HomeView>) -> Self {
        let description = cx.new(|cx| {
            TextInput::new(
                crate::i18n::tr("report.descriptionPlaceholder"),
                false,
                cx,
            )
            .with_multiline()
            .with_max_len(MAX_DESCRIPTION_LEN)
            .with_placeholder_alpha(1.0)
        });
        cx.subscribe(&description, |this, input, _: &Edited, cx| {
            if let Some(state) = this.report.as_mut() {
                let mut text = input.read(cx).text().to_owned();
                if text.chars().count() > MAX_DESCRIPTION_LEN {
                    text = text.chars().take(MAX_DESCRIPTION_LEN).collect();
                }
                state.description_text = text;
                cx.notify();
            }
        })
        .detach();
        Self {
            target,
            reason: None,
            app_reason: None,
            guild_reason: None,
            description,
            description_text: String::new(),
            loading: false,
            failed: false,
            scroll: gpui::ScrollHandle::new(),
        }
    }
}

/// One reason option: the reason value, its i18n label/description keys and
/// the icon asset. Mirrors the `REASON_OPTIONS` arrays of the React dialogs (identical for message
/// and user reports).
struct ReasonOption {
    reason: ItemReportReason,
    label_key: &'static str,
    desc_key: &'static str,
    icon: &'static str,
}

fn reason_options() -> Vec<ReasonOption> {
    vec![
        ReasonOption {
            reason: ItemReportReason::Spam,
            label_key: "report.reasons.spam",
            desc_key: "report.reasons.spamDesc",
            icon: "icons/solar-danger-triangle-bold.svg",
        },
        ReasonOption {
            reason: ItemReportReason::Harassment,
            label_key: "report.reasons.harassment",
            desc_key: "report.reasons.harassmentDesc",
            icon: "icons/solar-chat-square-bold.svg",
        },
        ReasonOption {
            reason: ItemReportReason::HateSpeech,
            label_key: "report.reasons.hateSpeech",
            desc_key: "report.reasons.hateSpeechDesc",
            icon: "icons/solar-shield-warning-bold.svg",
        },
        ReasonOption {
            reason: ItemReportReason::Nsfw,
            label_key: "report.reasons.nsfw",
            desc_key: "report.reasons.nsfwDesc",
            icon: "icons/solar-shield-bold.svg",
        },
        ReasonOption {
            reason: ItemReportReason::Underage,
            label_key: "report.reasons.underage",
            desc_key: "report.reasons.underageDesc",
            icon: "icons/solar-user-bold.svg",
        },
        ReasonOption {
            reason: ItemReportReason::SelfHarm,
            label_key: "report.reasons.selfHarm",
            desc_key: "report.reasons.selfHarmDesc",
            icon: "icons/solar-heart-bold.svg",
        },
        ReasonOption {
            reason: ItemReportReason::Violence,
            label_key: "report.reasons.violence",
            desc_key: "report.reasons.violenceDesc",
            icon: "icons/solar-danger-triangle-bold.svg",
        },
        ReasonOption {
            reason: ItemReportReason::Impersonation,
            label_key: "report.reasons.impersonation",
            desc_key: "report.reasons.impersonationDesc",
            icon: "icons/solar-user-cross-bold.svg",
        },
        ReasonOption {
            reason: ItemReportReason::Other2,
            label_key: "report.reasons.other",
            desc_key: "report.reasons.otherDesc",
            icon: "icons/solar-help-bold.svg",
        },
    ]
}

/// One app-report reason option (React `ReportAppDialog` `REPORT_REASONS`): the typed reason plus
/// its i18n label/description keys with Turkish fallbacks and the icon asset.
struct AppReasonOption {
    reason: ItemAppReportReason,
    label_key: &'static str,
    desc_key: &'static str,
    icon: &'static str,
}

/// React `ReportAppDialog.REPORT_REASONS` order: spam, malicious, harassment, nsfw, misleading,
/// hate_speech, other.
fn app_reason_options() -> Vec<AppReasonOption> {
    vec![
        AppReasonOption {
            reason: ItemAppReportReason::Spam,
            label_key: "report.appReasons.spam",
            desc_key: "report.appReasons.spamDesc",
            icon: "icons/solar-danger-triangle-bold.svg",
        },
        AppReasonOption {
            reason: ItemAppReportReason::Malicious,
            label_key: "report.appReasons.malicious",
            desc_key: "report.appReasons.maliciousDesc",
            icon: "icons/solar-danger-triangle-bold.svg",
        },
        AppReasonOption {
            reason: ItemAppReportReason::Harassment,
            label_key: "report.appReasons.harassment",
            desc_key: "report.appReasons.harassmentDesc",
            icon: "icons/solar-chat-square-bold.svg",
        },
        AppReasonOption {
            reason: ItemAppReportReason::Nsfw,
            label_key: "report.appReasons.nsfw",
            desc_key: "report.appReasons.nsfwDesc",
            icon: "icons/solar-shield-bold.svg",
        },
        AppReasonOption {
            reason: ItemAppReportReason::Misleading,
            label_key: "report.appReasons.misleading",
            desc_key: "report.appReasons.misleadingDesc",
            icon: "icons/solar-eye-bold.svg",
        },
        AppReasonOption {
            reason: ItemAppReportReason::HateSpeech,
            label_key: "report.appReasons.hateSpeech",
            desc_key: "report.appReasons.hateSpeechDesc",
            icon: "icons/solar-shield-warning-bold.svg",
        },
        AppReasonOption {
            reason: ItemAppReportReason::Other2,
            label_key: "report.appReasons.other",
            desc_key: "report.appReasons.otherDesc",
            icon: "icons/solar-help-bold.svg",
        },
    ]
}

impl HomeView {
    /// Opens the report dialog for the given target and focuses nothing (the reason list leads).
    pub(crate) fn open_report(&mut self, target: ReportTarget, cx: &mut Context<Self>) {
        self.report = Some(ReportState::new(target, cx));
        cx.notify();
    }

    /// Opens the user-report dialog for a user id, resolving the display name from the friends list
    /// and open DM participants (empty when unknown — the dialog falls back to the generic title).
    pub(crate) fn open_report_user(&mut self, user_id: i64, cx: &mut Context<Self>) {
        let username = self.report_username_for(user_id);
        // Report from a server member → carry the guild id; a DM report has none.
        let guild_id = self
            .server
            .as_ref()
            .and_then(|state| self.data().and_then(|data| data.guilds.get(state.guild)))
            .map(|guild| guild.id.clone());
        self.open_report(
            ReportTarget::User { user_id: user_id.to_string(), username, guild_id },
            cx,
        );
    }

    /// Opens the store-application report dialog (React `ReportAppDialog`).
    pub(crate) fn open_report_app(&mut self, app_id: String, app_name: String, cx: &mut Context<Self>) {
        self.open_report(ReportTarget::App { app_id, app_name }, cx);
    }

    /// Best-effort display name for a user id, from the friends directory then DM participants.
    fn report_username_for(&self, user_id: i64) -> String {
        let Some(data) = self.data() else { return String::new() };
        if let Some(f) = data.friends.iter().find(|f| f.friend_metadata.id == user_id) {
            let m = &f.friend_metadata;
            return if m.display_name.is_empty() { m.username.clone() } else { m.display_name.clone() };
        }
        for dm in &data.dms {
            if let Some(p) = dm.participant.as_ref().filter(|p| p.user_id == user_id) {
                return if p.display_name.is_empty() { p.username.clone() } else { p.display_name.clone() };
            }
            for p in &dm.participants {
                if p.user_id == user_id {
                    return if p.display_name.is_empty() { p.username.clone() } else { p.display_name.clone() };
                }
            }
        }
        String::new()
    }

    pub(crate) fn close_report(&mut self, cx: &mut Context<Self>) {
        if self.report.is_some() {
            self.report = None;
            cx.notify();
        }
    }

    fn report_select(&mut self, reason: ItemReportReason, cx: &mut Context<Self>) {
        if let Some(state) = self.report.as_mut() {
            state.reason = Some(reason);
            cx.notify();
        }
    }

    fn report_select_app(&mut self, reason: ItemAppReportReason, cx: &mut Context<Self>) {
        if let Some(state) = self.report.as_mut() {
            state.app_reason = Some(reason);
            cx.notify();
        }
    }

    fn report_submit(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.report.as_ref() else { return };
        if state.loading {
            return;
        }
        let description = {
            let trimmed = state.description_text.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        };
        let is_app = matches!(state.target, ReportTarget::App { .. });
        let is_guild = matches!(state.target, ReportTarget::Guild { .. });
        let guild_reason = state.guild_reason.clone();

        // A reason must be picked (the correct set per target). React: the "other" reason requires
        // a non-empty description.
        if is_guild {
            use crate::rest::types::discovery::ItemGuildReportReason;
            let Some(reason) = &guild_reason else { return };
            if reason == &ItemGuildReportReason::Other2 && description.is_none() {
                return;
            }
        } else if is_app {
            let Some(reason) = state.app_reason.clone() else { return };
            if reason == ItemAppReportReason::Other2 && description.is_none() {
                return;
            }
        } else {
            let Some(reason) = state.reason.clone() else { return };
            if reason == ItemReportReason::Other2 && description.is_none() {
                return;
            }
        }

        let reason = state.reason.clone();
        let app_reason = state.app_reason.clone();
        let Some(session) = self.data().map(|d| d.session.clone()) else { return };
        let target = state.target.clone();
        let draft = state.description.clone();

        if let Some(state) = self.report.as_mut() {
            state.loading = true;
            state.failed = false;
        }
        cx.notify();

        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            match target {
                ReportTarget::Guild { guild_id, .. } => {
                    let payload = crate::rest::types::discovery::ReportGuildPayload {
                        reason: guild_reason.unwrap_or_default(),
                        description,
                    };
                    crate::rest::discovery::report_discovery_guild(&api, &guild_id, &payload)
                }
                ReportTarget::Message { message_id, reported_user_id, guild_id, channel_id } => {
                    let reason = reason.unwrap_or_default();
                    let payload = ReportMessagePayload { reported_user_id, reason, description, guild_id, channel_id };
                    report_message(&api, &message_id, &payload)
                }
                ReportTarget::User { user_id, guild_id, .. } => {
                    let reason = reason.unwrap_or_default();
                    let payload = ReportUserPayload { reason, description, guild_id };
                    report_user(&api, &user_id, &payload)
                }
                ReportTarget::Voice { channel_id } => crate::rest::moderation::submit_moderation_report(
                    &api,
                    "voice",
                    &channel_id,
                    &serde_json::to_value(reason.unwrap_or_default()).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default(),
                    description.as_deref(),
                )
                .map(|_| ()),
                ReportTarget::App { app_id, .. } => {
                    let payload = ReportApplicationPayload { reason: app_reason.unwrap_or_default(), description };
                    report_application(&api, &app_id, &payload)
                }
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if !this.report.as_ref().is_some_and(|state| state.description == draft) {
                    return;
                }
                match result {
                    Ok(()) => this.close_report(cx),
                    Err(_) => {
                        if let Some(state) = this.report.as_mut() {
                            state.loading = false;
                            state.failed = true;
                        }
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// The report dialog overlay: `None` when closed.
    pub(crate) fn report_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.report.as_ref()?;
        let this = cx.entity();

        let (title, subtitle) = match &state.target {
            ReportTarget::Guild { name, .. } => (
                crate::i18n::format("report.guildTitle", &[("name", name)]),
                crate::i18n::tr("report.guildSubtitle").to_owned(),
            ),
            ReportTarget::Message { .. } => (
                crate::i18n::tr("report.title").to_owned(),
                crate::i18n::tr("report.subtitle").to_owned(),
            ),
            ReportTarget::User { username, .. } => {
                // React: `t('report.userTitle', { name })` → the "{{name}} Kullanıcısını Bildir"
                // template with `name` interpolated. `format` substitutes `{{name}}`; a missing name
                // falls back to the generic title so no raw `{{name}}` placeholder is ever shown.
                let title = if username.is_empty() {
                    crate::i18n::tr("report.reportUser").to_owned()
                } else {
                    crate::i18n::format("report.userTitle", &[("name", username)])
                };
                (title, crate::i18n::tr("report.userSubtitle").to_owned())
            }
            ReportTarget::Voice { .. } => (
                crate::i18n::tr("moderation.reportVoice").to_owned(),
                crate::i18n::tr_dynamic("moderation.voiceEvidenceDescription").to_owned(),
            ),
            ReportTarget::App { app_name, .. } => {
                // React: `t('report.appTitle', { name })` → "{{name}} uygulamasını bildir".
                let title = if app_name.is_empty() {
                    crate::i18n::tr("report.reportApp").to_owned()
                } else {
                    crate::i18n::format("report.appTitle", &[("name", app_name)])
                };
                (title, crate::i18n::tr("report.appSubtitle").to_owned())
            }
        };

        let header = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(4.0))
            .pl(px(20.0))
            .pr(px(56.0))
            .pt(px(20.0))
            .pb(px(16.0))
            .child(dialog_title(SharedString::from(title), 18.0))
            .child(dialog_description(SharedString::from(subtitle), 14.0));

        // Reason list: an inset rounded panel with a divider between rows.
        let is_app = matches!(state.target, ReportTarget::App { .. });
        let is_guild = matches!(state.target, ReportTarget::Guild { .. });
        let guild_selected = state.guild_reason.clone();
        use crate::rest::types::discovery::ItemGuildReportReason as GuildReason;
        let selected = state.reason.clone();
        let app_selected = state.app_reason.clone();
        let loading = state.loading;
        let mut list = div()
            .mx(px(20.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_inset(), 0.3))
            .overflow_hidden();
        // A normalized row descriptor so the Message/User and App reason sets render identically.
        // `action` carries the typed reason to select on click (exactly one of the two sets).
        enum RowAction {
            Item(ItemReportReason),
            App(ItemAppReportReason),
            Guild(GuildReason),
        }
        struct Row {
            label: &'static str,
            desc: &'static str,
            icon: &'static str,
            is_selected: bool,
            action: RowAction,
        }
        let rows: Vec<Row> = if is_guild {
            [
                (GuildReason::Inappropriate, "report.guildReasons.inappropriate", "report.guildReasons.inappropriateDesc", "icons/solar-danger-triangle-bold.svg"),
                (GuildReason::Spam, "report.guildReasons.spam", "report.guildReasons.spamDesc", "icons/solar-danger-circle-bold.svg"),
                (GuildReason::Harassment, "report.guildReasons.harassment", "report.guildReasons.harassmentDesc", "icons/solar-chat-square-bold.svg"),
                (GuildReason::Nsfw, "report.guildReasons.nsfw", "report.guildReasons.nsfwDesc", "icons/solar-shield-bold.svg"),
                (GuildReason::Misleading, "report.guildReasons.misleading", "report.guildReasons.misleadingDesc", "icons/solar-eye-bold.svg"),
                (GuildReason::Other2, "report.guildReasons.other", "report.guildReasons.otherDesc", "icons/solar-question-circle-bold-duotone.svg"),
            ].into_iter().map(|(reason, label, desc, icon)| Row {
                label: crate::i18n::tr(label),
                desc: crate::i18n::tr(desc),
                icon,
                is_selected: guild_selected.as_ref() == Some(&reason),
                action: RowAction::Guild(reason),
            }).collect()
        } else if is_app {
            app_reason_options()
                .into_iter()
                .map(|opt| Row {
                    label: crate::i18n::tr(opt.label_key),
                    desc: crate::i18n::tr(opt.desc_key),
                    icon: opt.icon,
                    is_selected: app_selected.as_ref() == Some(&opt.reason),
                    action: RowAction::App(opt.reason),
                })
                .collect()
        } else {
            reason_options()
                .into_iter()
                .map(|opt| Row {
                    label: crate::i18n::tr(opt.label_key),
                    desc: crate::i18n::tr(opt.desc_key),
                    icon: opt.icon,
                    is_selected: selected.as_ref() == Some(&opt.reason),
                    action: RowAction::Item(opt.reason),
                })
                .collect()
        };
        let last = rows.len().saturating_sub(1);
        for (index, row_spec) in rows.into_iter().enumerate() {
            let is_selected = row_spec.is_selected;
            let action = row_spec.action;
            let label = row_spec.label;
            let desc = row_spec.desc;
            let icon_path = row_spec.icon;
            let (chip_bg, chip_fg) = if is_selected {
                (Theme::accent_subtle(), Theme::accent_primary_text())
            } else {
                (alpha(Theme::surface_overlay(), 0.7), Theme::text_tertiary())
            };
            let mut row = div()
                .id(SharedString::from(format!("report-reason-{index}")))
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(16.0))
                .py(px(10.0))
                .when(index != last, |d| d.border_b_1().border_color(Theme::border_subtle()))
                .when(is_selected, |d| d.bg(Theme::accent_subtle()))
                .when(!loading, |d| {
                    d.cursor_pointer()
                        .when(!is_selected, |d| d.hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5))))
                })
                .child(
                    div()
                        .size(px(28.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .bg(chip_bg)
                        .child(icon(icon_path, 16.0, chip_fg)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .line_height(px(18.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(if is_selected { Theme::text_primary() } else { Theme::text_secondary() })
                                .child(SharedString::from(label)),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(15.0))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(desc)),
                        ),
                );
            if is_selected {
                row = row.child(
                    div()
                        .size(px(24.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(Theme::accent_subtle())
                        .child(icon("icons/lucide-check.svg", 14.0, Theme::accent_primary_text())),
                );
            }
            if !loading {
                let this = this.clone();
                row = row.on_click(move |_, _, cx| match &action {
                    RowAction::Guild(reason) => {
                        this.update(cx, |view, cx| {
                            if let Some(state) = view.report.as_mut() {
                                state.guild_reason = Some(reason.clone());
                                cx.notify();
                            }
                        });
                    }
                    RowAction::Item(reason) => {
                        let reason = reason.clone();
                        this.update(cx, |view, cx| view.report_select(reason, cx));
                    }
                    RowAction::App(reason) => {
                        let reason = reason.clone();
                        this.update(cx, |view, cx| view.report_select_app(reason, cx));
                    }
                });
            }
            list = list.child(row);
        }

        // Description (shown once a reason is picked). React makes it required for "other".
        let has_selection = if is_guild { guild_selected.is_some() } else if is_app { app_selected.is_some() } else { selected.is_some() };
        let is_other = if is_guild {
            guild_selected == Some(GuildReason::Other2)
        } else if is_app {
            app_selected.as_ref() == Some(&ItemAppReportReason::Other2)
        } else {
            selected.as_ref() == Some(&ItemReportReason::Other2)
        };
        let desc_len = state.description_text.chars().count();
        let desc_input = state.description.clone();
        let focus_input = desc_input.clone();
        let description_block = has_selection.then(|| {
            let label = if is_other {
                crate::i18n::tr("report.descriptionRequired")
            } else {
                crate::i18n::tr("report.descriptionOptional")
            };
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .px(px(20.0))
                .pt(px(16.0))
                .pb(px(16.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(label)),
                )
                .child(
                    div()
                        .id("report-desc-field")
                        .h(px(76.0))
                        .w_full()
                        .flex()
                        .items_start()
                        .px(px(12.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(Theme::border_subtle())
                        .bg(alpha(Theme::surface_inset(), 0.3))
                        .on_mouse_down(MouseButton::Left, move |_, window, cx| focus_input.read(cx).focus(window))
                        .child(div().flex_1().min_w_0().h_full().child(desc_input)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(format!("{desc_len}/{MAX_DESCRIPTION_LEN}"))),
                        )
                        .when(is_other && state.description_text.trim().is_empty(), |d| {
                            d.child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(Theme::text_danger())
                                    .child(SharedString::from(crate::i18n::tr("report.descriptionRequiredHint"))),
                            )
                        }),
                )
        });

        // Footer: optional inline error + the danger submit button.
        let can_submit =
            has_selection && (!is_other || !state.description_text.trim().is_empty());
        let failed = state.failed;
        let footer = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .flex_none()
            .px(px(20.0))
            .py(px(16.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_base(), 0.5))
            .when(failed, |d| {
                d.child(
                    div()
                        .text_size(px(13.0))
                        .text_color(Theme::text_danger())
                        .child(SharedString::from(crate::i18n::tr("moderation.failed"))),
                )
            })
            .child({
                let this = this.clone();
                // Reuse the shared `SubmitButton` component (`crate::ui::Btn`), same as the login
                // "Giriş Yap" button — the danger kind gives React's red submit style, with its
                // own loading spinner and disabled state, so no bespoke button markup here.
                // React: `disabledReason={isOther && !description.trim() ? hint : undefined}` —
                // the "açıklama gerekli" bubble shows only when "Diğer" is picked with an empty
                // description. `Btn::disabled_reason` renders that bubble on hover while disabled.
                let mut btn = crate::ui::Btn::new("report-submit", crate::i18n::tr("report.submit"))
                    .kind(crate::ui::BtnKind::Danger)
                    .loading(loading)
                    .disabled(!can_submit)
                    .on_click(move |_, _, cx| {
                        this.update(cx, |view, cx| view.report_submit(cx));
                    });
                if is_other && state.description_text.trim().is_empty() {
                    btn = btn.disabled_reason(crate::i18n::tr("report.descriptionRequiredHint"));
                }
                btn
            });

        // Middle region: the reason list + description, scrollable so a tall dialog (9 reasons +
        // description) never overflows the screen and pushes the submit button off-screen (SORUN 1).
        // React: `flex-1 min-h-0 overflow-y-auto` with the header + footer fixed.
        //
        // The scroll viewport needs a DEFINITE height for `overflow_y_scroll` to clip and scroll.
        // `flex_1 min_h_0` only yields that when the flex PARENT has a definite height to divide —
        // but the card here is sized by `max_h` (a maximum, not a definite size) inside the plain
        // `Dialog` whose overlay is `items_center` (no stretch), so no definite height flows down.
        // Taffy then resolves `flex_1`'s basis from content and the scroll child grows to its full
        // content height: viewport == content, `max_offset` == 0, the wheel moves nothing, and the
        // card's own cap just clips the list ("Kendine Zarar"da kesiliyor). This mirrors
        // `create_group.rs`'s working `cg-members`, which caps the scroll div DIRECTLY with
        // `max_h`. So cap the scroll div itself: 640 (card) − ~80 (header) − ~92 (footer with
        // error line) leaves ~468px of definite scrollable space, and the bare scroll div (not
        // `flex_1`) takes exactly its content height up to that cap.
        // Match `create_group.rs`'s working `cg-members` EXACTLY: the `.relative()` wrapper is
        // ALSO capped with `max_h` (not just the inner scroll div), so the whole middle region has
        // a definite ceiling that does not depend on the card's flex resolution. The inner scroll
        // div caps at the same height and clips/scrolls; the list + description stack inside it.
        // Match `create_group.rs`'s working `cg-members` EXACTLY. The KEY: the `overflow_y_scroll`
        // div must NOT be a flex container. When the scroll div is itself `flex flex_col`, Taffy
        // shrinks its flex children to fit the `max_h` ceiling (content == viewport, `max_offset`
        // == 0, the wheel moves nothing and the list is merely clipped) — which is exactly what the
        // runtime showed (`viewport=468 content=468 scrolled=0`). So the scroll div holds a SINGLE
        // non-flex child (`report-body`) that stacks the list + description in normal block flow at
        // its intrinsic height; the scroll div then measures content > viewport and scrolls.
        let scroll = state.scroll.clone();
        let middle = div()
            .relative()
            .max_h(px(468.0))
            .child(
                div()
                    .id("report-scroll")
                    .max_h(px(468.0))
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .pb(px(4.0))
                            .child(list)
                            .children(description_block),
                    ),
            )
            .child(crate::ui::scrollbar::div_scrollbar("report-scrollbar", &scroll));

        let dismiss = this.clone();
        Some(
            Dialog::new("report")
                .plain()
                .max_width(420.0)
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |view, cx| view.close_report(cx));
                })
                .child(
                    // Cap the card height so header + scrollable reasons + footer always fit; the
                    // middle region scrolls. React `max-h-[85dvh]`; a fixed ~640px is a safe cap for
                    // the desktop window (close to React's 85vh on a typical height).
                    div()
                        .flex()
                        .flex_col()
                        .min_h_0()
                        .max_h(px(640.0))
                        .child(header)
                        .child(middle)
                        .child(footer),
                )
                .into_any_element(),
        )
    }
}
