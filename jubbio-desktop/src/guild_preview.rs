//! The "join a server" flow for a non-member guild on the discover page
//! (`components/app/GuildPreviewModal.tsx` + `components/app/ApplicationFormDialog.tsx`, wired
//! together by `DiscoveryGuildCard.tsx`'s `handleCardClick` / `handleJoin`).
//!
//! React, the single source of truth: clicking a card the user is NOT a member of opens
//! `GuildPreviewModal` (banner, avatar, name + verified/creator marks, online/member counts,
//! description, a "Topluluğa Katıl" button). Pressing join calls `joinGuild(guildId)`:
//!   * no application required → the server is added and navigated to (React's optimistic
//!     `addServerIfNotExists` + `setTimeout(navigate, 500)`); here we ask the gateway for a fresh
//!     snapshot (the backend's GUILD_CREATE refreshes `data.guilds`) and navigate once the guild
//!     appears.
//!   * `application_required` + `application_pending` → the "başvurunuz beklemede" panel.
//!   * `application_required` with questions → `ApplicationFormDialog`: a two-column modal (server
//!     info left, a scrollable list of answer fields right), submitted with `applyToGuild`, then a
//!     "başvuru gönderildi" success panel.
//!
//! Dialog shell reuses the plain `Dialog` layer pattern of `report_dialog.rs` / `create_group.rs`;
//! the scroll area for the question list follows the `create_group.rs` `cg-members` pattern (a
//! non-flex single child inside a `max_h` `overflow_y_scroll` div so the wheel actually scrolls).
use crate::app_api::AppApi;
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::guilds::{apply_to_guild, join_guild, ApplyToGuildAnswers, JoinGuildResponseQuestions, JoinRequirements};
use crate::rest::types::discovery::DiscoveryGuild;
use crate::theme::{alpha, Theme};
use crate::ui::dialog::{dialog_description, dialog_title, Dialog};
use crate::ui::{icon, Btn, BtnKind};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, MouseButton, SharedString};

mod requirements;

const MAX_ANSWER_LEN: usize = 1000;

/// One application question + its answer input (React `ApplicationQuestion` + the `answers` map).
pub struct AppQuestion {
    pub id: String,
    pub question: String,
    pub required: bool,
    pub input: Entity<TextInput>,
    /// Mirror of the input text, kept in sync on each edit (for the counter + can-submit).
    pub answer: String,
}

/// Which view the dialog is showing (React's modal switch inside the card).
pub enum PreviewPhase {
    /// The guild preview with the join button (`GuildPreviewModal`).
    Preview,
    /// Direct joins have no parent dialog to hold a persistent error.
    Requirements { notice: JoinRequirements, discovery: bool },
    /// The application form, waiting on the user to answer and submit.
    Application { questions: Vec<AppQuestion> },
    /// An application already exists for this guild (`pending`).
    ApplicationPending,
    /// The application was submitted successfully.
    ApplicationSent,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TagAccess { Member, InviteOnly, Join }

/// Open/close + transient state of the join flow for one guild.
pub struct GuildPreviewState {
    pub(crate) direct_join: bool,
    pub(crate) tag_access: Option<TagAccess>,
    epoch: u64,
    pub guild: DiscoveryGuild,
    pub phase: PreviewPhase,
    requirements: Option<JoinRequirements>,
    /// A join / apply request is in flight.
    pub loading: bool,
    /// Scroll handle for the question list (Application phase).
    pub scroll: gpui::ScrollHandle,
}

/// Compact count (React `formatMemberCount`): 1.5M / 1.5K / plain.
fn format_count(count: i64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}K", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}


impl HomeView {
    /// Opens the guild-preview modal for a non-member guild (React `handleCardClick` else-branch).
    pub(crate) fn open_guild_preview(&mut self, guild: DiscoveryGuild, cx: &mut Context<Self>) {
        self.tag_preview_request = None;
        self.guild_preview = Some(GuildPreviewState {
            tag_access: None,
            direct_join: false,
            epoch: crate::navigation::next_request_epoch(),
            guild,
            phase: PreviewPhase::Preview,
            requirements: None,
            loading: false,
            scroll: gpui::ScrollHandle::new(),
        });
        cx.notify();
    }

    pub(crate) fn discovery_requirements_epoch(&self) -> Option<u64> {
        let state = self.guild_preview.as_ref()?;
        matches!(state.phase, PreviewPhase::Requirements { discovery: true, .. }).then_some(state.epoch)
    }

    pub(crate) fn discovery_requirements_open(&self) -> bool {
        self.discovery_requirements_epoch().is_some()
    }

    pub(crate) fn show_join_requirements(
        &mut self,
        guild: DiscoveryGuild,
        notice: JoinRequirements,
        discovery: bool,
        cx: &mut Context<Self>,
    ) {
        if discovery {
            if let Some(state) = self.guild_preview.as_mut().filter(|s| s.guild.id == guild.id) {
                if let PreviewPhase::Requirements { notice: previous, discovery: true } = &mut state.phase {
                    // A background refresh must not replace the dialog while
                    // the user is reviewing a requirement or clicking Retry.
                    *previous = notice;
                    cx.notify();
                    return;
                }
            }
        }
        self.open_guild_preview(guild, cx);
        if let Some(state) = self.guild_preview.as_mut() {
            state.direct_join = true;
            state.phase = PreviewPhase::Requirements { notice, discovery };
        }
    }

    pub(crate) fn open_guild_application(
        &mut self,
        guild: DiscoveryGuild,
        response: crate::rest::invites::JoinGuildByInviteCodeResponse,
        cx: &mut Context<Self>,
    ) {
        let questions = response.questions.unwrap_or_default();
        // Older invite replies signalled "pending" by omitting all questions.
        let pending = response.application_pending.unwrap_or(questions.is_empty());
        self.open_guild_preview(guild, cx);
        if let Some(state) = self.guild_preview.as_mut() {
            state.direct_join = true;
            state.requirements = response.join_requirements;
            state.phase = Self::application_phase(pending, questions, cx);
        }
        self.close_invite_modal(cx);
    }

    fn application_phase(
        pending: bool,
        questions: Vec<JoinGuildResponseQuestions>,
        cx: &mut Context<Self>,
    ) -> PreviewPhase {
        if pending {
            return PreviewPhase::ApplicationPending;
        }
        let questions = questions
            .into_iter()
            .map(|q| {
                let placeholder = q.placeholder.clone().unwrap_or_else(|| {
                    crate::i18n::tr("invite.modal.answerPlaceholder").to_owned()
                });
                let input = cx.new(|cx| {
                    TextInput::new(SharedString::from(placeholder), false, cx).with_placeholder_alpha(1.0)
                });
                let qid = q.id.clone();
                cx.subscribe(&input, move |this, input, _: &Edited, cx| {
                    if let Some(state) = this.guild_preview.as_mut() {
                        if let PreviewPhase::Application { questions } = &mut state.phase {
                            if let Some(entry) = questions.iter_mut().find(|e| e.id == qid) {
                                let mut text = input.read(cx).text().to_owned();
                                if text.chars().count() > MAX_ANSWER_LEN {
                                    text = text.chars().take(MAX_ANSWER_LEN).collect();
                                }
                                entry.answer = text;
                                cx.notify();
                            }
                        }
                    }
                })
                .detach();
                AppQuestion {
                    id: q.id,
                    question: q.question,
                    required: q.required,
                    input,
                    answer: String::new(),
                }
            })
            .collect();
        PreviewPhase::Application { questions }
    }

    pub(crate) fn close_guild_preview(&mut self, cx: &mut Context<Self>) {
        self.tag_preview_request = None;
        if self.discovery_requirements_open() {
            self.clear_discovery_requirements_review();
        }
        if self.guild_preview.is_some() {
            self.guild_preview = None;
            cx.notify();
        }
    }

    /// Presses the join button (React `handleJoin`): POST `joinGuild`, then branch on the answer.
    pub(crate) fn guild_preview_join(&mut self, cx: &mut Context<Self>) {
        let scope = self.guild_preview.as_ref().map(|state| state.guild.id.clone());
        match self.guild_preview.as_ref().and_then(|state| state.tag_access) {
            Some(TagAccess::Member) => {
                self.close_guild_preview(cx);
                self.close_profile_modal(cx);
                if let Some(id) = scope { self.navigate_to_joined_guild(id, 0, cx); }
                return;
            }
            Some(TagAccess::InviteOnly) => return,
            _ => {}
        }
        if !self.guard_moderation(crate::moderation_ui::Action::GuildJoin, scope.as_deref(), cx) { return; }
        let Some(state) = self.guild_preview.as_ref() else {
            return;
        };
        if state.loading {
            return;
        }
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let guild_id = state.guild.id.clone();
        let epoch = state.epoch;
        let generation = self.realtime.generation;

        if let Some(state) = self.guild_preview.as_mut() {
            state.loading = true;
        }
        cx.notify();

        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            join_guild(&api, &guild_id)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                let Some(state) = this.guild_preview.as_mut().filter(|state| state.epoch == epoch) else {
                    return;
                };
                state.loading = false;
                match result {
                    Ok(response) => {
                        if response.application_required == Some(true) || response.application_pending == Some(true) {
                            state.requirements = response.join_requirements;
                            state.phase = Self::application_phase(
                                response.application_pending == Some(true),
                                response.questions.unwrap_or_default(),
                                cx,
                            );
                            cx.notify();
                        } else {
                            if state.direct_join || state.tag_access.is_some() {
                                let guild = state.guild.clone();
                                let from_tag = state.tag_access.is_some();
                                if let Some(data) = this.data_mut() {
                                    if !data.guilds.iter().any(|row| row.id == guild.id) {
                                        data.guilds.push(crate::app_api::GuildSummary {
                                            id: guild.id.clone(),
                                            name: guild.name,
                                            avatar_url: guild.avatar_url,
                                            banner_url: guild.banner_url,
                                            member_count: Some(guild.member_count.saturating_add(1)),
                                            ..Default::default()
                                        });
                                    }
                                }
                                this.close_guild_preview(cx);
                                if from_tag { this.close_profile_modal(cx); }
                                this.navigate_to_joined_guild(guild.id, 0, cx);
                                return;
                            }
                            // Direct join: refresh the guild list from the gateway and navigate to
                            // the new guild once it lands (React's optimistic add + delayed nav).
                            if let Some(gateway) = this.gateway.as_ref() {
                                gateway.fresh_snapshot();
                            }
                            let guild_id = state.guild.id.clone();
                            this.close_guild_preview(cx);
                            this.navigate_to_joined_guild(guild_id, 0, cx);
                        }
                    }
                    Err(error) => {
                        let requirements = JoinRequirements::from_error(&error);
                        if state.direct_join {
                            if let Some(notice) = requirements {
                                let guild = state.guild.clone();
                                let discovery = this.has_discovery_guest();
                                if discovery {
                                    this.discovery_join_denied(notice, cx);
                                } else {
                                    this.show_join_requirements(guild, notice, false, cx);
                                }
                            } else {
                                this.close_guild_preview(cx);
                            }
                        } else {
                            state.requirements = requirements;
                        }
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// Waits for a freshly-joined guild to appear in `data.guilds` (the gateway snapshot is
    /// asynchronous), then opens it. Retries a few times (~2.5s total) before giving up quietly.
    pub(crate) fn navigate_to_joined_guild(&mut self, guild_id: String, attempt: u32, cx: &mut Context<Self>) {
        if let Some(position) = self
            .data()
            .and_then(|data| data.guilds.iter().position(|g| g.id == guild_id))
        {
            self.select_by_user(Some(position), cx);
            return;
        }
        if attempt >= 25 {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(100))
                .await;
            let _ = this.update(cx, |this, cx| {
                this.navigate_to_joined_guild(guild_id, attempt + 1, cx);
            });
        })
        .detach();
    }

    /// Submits the application form (React `ApplicationFormDialog.handleSubmit`): POST `applyToGuild`
    /// with the non-empty answers, then show the success panel.
    fn guild_preview_submit_application(&mut self, cx: &mut Context<Self>) {
        let scope = self.guild_preview.as_ref().map(|state| state.guild.id.clone());
        if !self.guard_moderation(crate::moderation_ui::Action::GuildJoin, scope.as_deref(), cx) { return; }
        let Some(state) = self.guild_preview.as_ref() else {
            return;
        };
        if state.loading {
            return;
        }
        let PreviewPhase::Application { questions } = &state.phase else {
            return;
        };
        // React: required questions with an empty answer block submit.
        if questions.iter().any(|q| q.required && q.answer.trim().is_empty()) {
            return;
        }
        let answers: Vec<ApplyToGuildAnswers> = questions
            .iter()
            .filter(|q| !q.answer.trim().is_empty())
            .map(|q| ApplyToGuildAnswers {
                question_id: q.id.clone(),
                question: q.question.clone(),
                answer: q.answer.trim().to_owned(),
            })
            .collect();
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let guild_id = state.guild.id.clone();
        let epoch = state.epoch;
        let generation = self.realtime.generation;

        if let Some(state) = self.guild_preview.as_mut() {
            state.loading = true;
        }
        cx.notify();

        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            apply_to_guild(&api, &guild_id, &answers)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                let Some(state) = this.guild_preview.as_mut().filter(|s| s.epoch == epoch) else {
                    return;
                };
                state.loading = false;
                match result {
                    Ok(response) => {
                        state.requirements = response.join_requirements;
                        state.phase = PreviewPhase::ApplicationSent;
                    }
                    Err(error) => {
                        if let Some(notice) = JoinRequirements::from_error(&error) {
                            state.requirements = Some(notice);
                            state.scroll.set_offset(gpui::point(px(0.), px(0.)));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The join-flow overlay: `None` when closed.
    pub(crate) fn guild_preview_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.guild_preview.as_ref()?;
        if self.settings_open() || (state.direct_join && matches!(state.phase, PreviewPhase::Preview)) {
            return None;
        }
        match &state.phase {
            PreviewPhase::Preview => Some(self.guild_preview_card(cx)),
            PreviewPhase::Requirements { notice, discovery } => {
                let retry = *discovery;
                let epoch = state.epoch;
                let dismiss = cx.entity();
                let action = if retry {
                    div().debug_selector(|| "join-conditions-retry".into()).child(
                        Btn::new("join-conditions-retry", crate::i18n::tr("common.retry"))
                            .rtl(crate::i18n::rtl())
                            .icon("icons/lucide-refresh-cw.svg")
                            .height(40.)
                            .on_click(cx.listener(move |home, _, _, cx| {
                                home.recheck_discovery_requirements(epoch, cx);
                            }))
                    )
                } else {
                    div().child(Btn::new("join-conditions-close", crate::i18n::tr("invite.modal.close"))
                        .kind(BtnKind::Secondary)
                        .height(40.)
                        .on_click(cx.listener(|view, _, _, cx| view.close_guild_preview(cx))))
                };
                let body = div()
                    .px(px(20.)).pb(px(20.)).pt(px(28.))
                    .flex()
                    .flex_col()
                    .gap(px(20.))
                    .relative()
                    .child(requirements::header_light())
                    .child(notice.standalone_header())
                    .child(div().id("join-conditions-scroll").max_h(px(340.)).overflow_y_scroll()
                        .child(notice.checklist(true, cx)))
                    .child(action);
                Some(Dialog::new("join-conditions")
                    .rtl(crate::i18n::rtl())
                    .plain()
                    .max_width(448.)
                    .corner_radius(16.)
                    .on_dismiss(move |_, cx| dismiss.update(cx, |view, cx| view.close_guild_preview(cx)))
                    .child(body)
                    .into_any_element())
            }
            PreviewPhase::ApplicationPending => Some(self.guild_application_status(true, cx)),
            PreviewPhase::ApplicationSent => Some(self.guild_application_status(false, cx)),
            PreviewPhase::Application { .. } => Some(self.guild_application_form(cx)),
        }
    }

    /// The preview card (React `GuildPreviewModal`).
    fn guild_preview_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let state = self.guild_preview.as_ref().unwrap();
        let guild = state.guild.clone();
        let loading = state.loading;
        let access = state.tag_access;
        let notice = state.requirements.as_ref().map(|notice| notice.panel(cx));

        let banner_src = guild.discovery_splash_url.as_deref().or(guild.banner_url.as_deref());
        let banner_image = banner_src.and_then(|url| {
            self.images.get_cover_playing(url, 448, 160, true, cx).map(|r| (url.to_owned(), r))
        });

        // Banner band with the soft accent gradient fallback and a bottom fade into the card.
        let banner = div()
            .w_full()
            .h(px(160.0))
            .flex_none()
            .relative()
            .overflow_hidden()
            .rounded_tl(px(15.0))
            .rounded_tr(px(15.0))
            .bg(gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.2), 0.0),
                gpui::linear_color_stop(alpha(Theme::surface_overlay(), 1.0), 1.0),
            ))
            .children(banner_image.map(|(url, rendered)| {
                crate::media::picture(rendered, format!("preview-banner-{url}"))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Fill)
                    .rounded_tl(px(15.0))
                    .rounded_tr(px(15.0))
            }))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_tl(px(15.0))
                    .rounded_tr(px(15.0))
                    .bg(gpui::linear_gradient(
                        0.0,
                        gpui::linear_color_stop(Theme::surface_raised(), 0.0),
                        gpui::linear_color_stop(alpha(Theme::surface_raised(), 0.0), 1.0),
                    )),
            );

        let avatar = self.avatar_animated_shaped(guild.avatar_url.as_deref(), &guild.name, 80.0, 20.0, Some(16.0), cx);

        // Name + verified / creator marks.
        let name_row = div()
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.0))
            .mb(px(8.0))
            .child(
                div()
                    .flex_initial()
                    .min_w_0()
                    .truncate()
                    .text_size(px(20.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(Theme::text_primary())
                    .child(SharedString::from(guild.name.clone())),
            )
            .children(guild.server_tag.as_ref().filter(|tag| tag.valid()).map(crate::server_tag::badge))
            .children(guild.is_verified.then(|| {
                icon(
                    "icons/solar-verified-check-bold.svg",
                    20.0,
                    Theme::accent_primary_text(),
                )
            }))
            .children(guild.is_creator.then(|| {
                icon(
                    "icons/solar-clapperboard-play-bold-duotone.svg",
                    20.0,
                    crate::theme::tw::red_400(),
                )
            }));

        // Online / member counts.
        let stats = div()
            .flex()
            .items_center()
            .gap(px(16.0))
            .mb(px(16.0))
            .text_size(px(14.0))
            .text_color(Theme::text_muted())
            .children((guild.online_count > 0).then(|| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().size(px(8.0)).rounded_full().bg(Theme::accent_primary()))
                    .child(SharedString::from(format!(
                        "{} {}",
                        format_count(guild.online_count),
                        crate::i18n::tr("discover.online")
                    )))
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().size(px(8.0)).rounded_full().bg(alpha(Theme::text_muted(), 0.5)))
                    .child(SharedString::from(format!(
                        "{} {}",
                        format_count(guild.member_count),
                        crate::i18n::tr("discover.members")
                    ))),
            );

        let description = guild.description.as_deref().filter(|d| !d.is_empty()).map(|desc| {
            div()
                .mb(px(20.0))
                .max_h(px(88.0))
                .overflow_hidden()
                .text_size(px(14.0))
                .line_height(px(20.0))
                .text_color(Theme::text_secondary())
                .child(SharedString::from(desc.to_owned()))
        });

        let join_btn = {
            let this = this.clone();
            Btn::new(
                "preview-join",
                crate::i18n::tr(if access == Some(TagAccess::Member) { "serverTag.open" } else { "discover.joinCommunity" }),
            )
            .kind(BtnKind::Default)
            .loading(loading)
            .on_click(move |_, _, cx| {
                this.update(cx, |view, cx| view.guild_preview_join(cx));
            })
        };

        let body = div()
            .px(px(20.0))
            .pb(px(20.0))
            .mt(px(-40.0))
            .relative()
            .flex()
            .flex_col()
            .child(
                // Avatar with the surface-raised ring (React `ring-6 ring-surface-raised`).
                div()
                    .mb(px(16.0))
                    .rounded(px(16.0))
                    .border(px(2.0))
                    .border_color(Theme::border_subtle())
                    .w(px(84.0))
                    .child(avatar),
            )
            .child(name_row)
            .when(access.is_none() || guild.member_count > 0, |body| body.child(stats))
            .children(description)
            .children(notice.map(|panel| panel.mb(px(12.))))
            .when_else(access == Some(TagAccess::InviteOnly),
                |body| body.child(div().text_size(px(14.0)).text_color(Theme::text_secondary()).child(crate::i18n::tr("serverTag.inviteOnly"))),
                |body| body.child(join_btn));

        let dismiss = this.clone();
        Dialog::new("guild-preview")
            .plain()
            .corner_radius(16.0)
            .max_width(448.0)
            .on_dismiss(move |_, cx| {
                dismiss.update(cx, |view, cx| view.close_guild_preview(cx));
            })
            .child(div().flex().flex_col().child(banner).child(body))
            .into_any_element()
    }

    /// The pending / sent status panel (React `ApplicationFormDialog` pending + submitted states).
    fn guild_application_status(&mut self, pending: bool, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let (icon_asset, icon_color, icon_bg, title, desc) = if pending {
            (
                "icons/solar-clock-circle-bold-duotone.svg",
                crate::theme::tw::blue_400(),
                alpha(crate::theme::tw::blue_500(), 0.15),
                crate::i18n::tr("invite.modal.applicationPendingTitle"),
                crate::i18n::tr("invite.modal.applicationPendingDesc"),
            )
        } else {
            (
                "icons/solar-check-circle-bold-duotone.svg",
                crate::theme::tw::emerald_400(),
                alpha(crate::theme::tw::emerald_500(), 0.15),
                crate::i18n::tr("invite.modal.applicationSent"),
                crate::i18n::tr("invite.modal.applicationSentDesc"),
            )
        };

        let close_btn = {
            let this = this.clone();
            div()
                .id("preview-status-close")
                .mt(px(12.0))
                .h(px(40.0))
                .px(px(32.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.0))
                .cursor_pointer()
                .bg(alpha(Theme::surface_inset(), 0.4))
                .border_1()
                .border_color(Theme::border_subtle())
                .hover(|s| s.bg(Theme::interactive_muted()))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(SharedString::from(crate::i18n::tr("invite.modal.close"))),
                )
                .on_click(move |_, _, cx| {
                    this.update(cx, |view, cx| view.close_guild_preview(cx));
                })
        };

        let dismiss = this.clone();
        Dialog::new("guild-application-status")
            .plain()
            .max_width(384.0)
            .on_dismiss(move |_, cx| {
                dismiss.update(cx, |view, cx| view.close_guild_preview(cx));
            })
            .child(
                div()
                    .px(px(24.0))
                    .py(px(48.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .size(px(64.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(icon_bg)
                            .child(icon(icon_asset, 32.0, icon_color)),
                    )
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(title)),
                    )
                    .child(
                        div()
                            .max_w(px(280.0))
                            .text_size(px(14.0))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(desc)),
                    )
                    .children(self.guild_preview.as_ref().and_then(|s| s.requirements.as_ref()).map(|notice| notice.panel(cx)))
                    .child(close_btn),
            )
            .into_any_element()
    }

    /// The application form (React `ApplicationFormDialog` two-column layout).
    fn guild_application_form(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        // Snapshot everything the render needs, so the `avatar_shaped` call below can take
        // `&mut self` without holding an immutable borrow of `self.guild_preview`.
        let (guild, loading, scroll, questions) = {
            let Some(state) = self.guild_preview.as_ref() else {
                return div().into_any_element();
            };
            let PreviewPhase::Application { questions } = &state.phase else {
                // Unreachable (the caller dispatches), but keep the type total.
                return div().into_any_element();
            };
            let snapshot: Vec<(String, String, bool, Entity<TextInput>, String)> = questions
                .iter()
                .map(|q| {
                    (
                        q.id.clone(),
                        q.question.clone(),
                        q.required,
                        q.input.clone(),
                        q.answer.clone(),
                    )
                })
                .collect();
            (state.guild.clone(), state.loading, state.scroll.clone(), snapshot)
        };

        let can_submit = !questions
            .iter()
            .any(|(_, _, required, _, answer)| *required && answer.trim().is_empty());

        // ── Left panel: server info ──
        let avatar = self.avatar_shaped(guild.avatar_url.as_deref(), &guild.name, 80.0, 20.0, Some(16.0), cx);
        let left = div()
            .w(px(280.0))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .p(px(28.0))
            .bg(alpha(Theme::surface_base(), 0.5))
            .border_r_1()
            .border_color(Theme::border_default())
            .child(
                div()
                    .mb(px(8.0))
                    .rounded(px(16.0))
                    .border(px(2.0))
                    .border_color(Theme::border_subtle())
                    .child(avatar),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .max_w_full()
                    .gap(px(8.0))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(18.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(guild.name.clone())),
                    )
                    .children(guild.server_tag.as_ref().filter(|tag| tag.valid()).map(crate::server_tag::badge)),
            )
            .children(guild.description.as_deref().filter(|d| !d.is_empty()).map(|desc| {
                div()
                    .max_w(px(220.0))
                    .max_h(px(60.0))
                    .overflow_hidden()
                    .text_size(px(14.0))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(desc.to_owned()))
            }))
            .child(
                div()
                    .mt(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .children((guild.online_count > 0).then(|| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().size(px(8.0)).rounded_full().bg(crate::theme::tw::emerald_400()))
                            .child(SharedString::from(format!(
                                "{} {}",
                                format_count(guild.online_count),
                                crate::i18n::tr("invite.modal.online")
                            )))
                    }))
                    .children((guild.member_count > 0).then(|| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().size(px(8.0)).rounded_full().bg(Theme::surface_inset()))
                            .child(SharedString::from(format!(
                                "{} {}",
                                format_count(guild.member_count),
                                crate::i18n::tr("invite.modal.members")
                            )))
                    })),
            );

        // ── Right panel: the question list + action buttons ──
        let header = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .pb(px(16.0))
            .child(dialog_title(
                SharedString::from(crate::i18n::tr("invite.modal.applicationForm")),
                16.0,
            ))
            .child(dialog_description(
                SharedString::from(crate::i18n::tr("invite.modal.applicationFormDesc")),
                14.0,
            ));

        // The scrollable question list. Follows the `create_group.rs` `cg-members` pattern: the
        // `overflow_y_scroll` div is NOT a flex container and holds a single non-flex child that
        // stacks the fields at their intrinsic height, so content > viewport and the wheel scrolls.
        let mut fields = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .pb(px(4.0))
            .children(self.guild_preview.as_ref().and_then(|s| s.requirements.as_ref()).map(|notice| notice.panel(cx)));
        let total = questions.len();
        for (i, (qid, question, required, input, answer)) in questions.iter().enumerate() {
            let input = input.clone();
            let focus_input = input.clone();
            let len = answer.chars().count();
            let label_mark = if *required {
                div()
                    .text_size(px(10.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(crate::theme::tw::amber_500())
                    .child("*")
                    .into_any_element()
            } else {
                div()
                    .text_size(px(10.0))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(format!(
                        "({})",
                        crate::i18n::tr("serverSettings.onboarding.optional")
                    )))
                    .into_any_element()
            };
            fields = fields.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(format!("{}.", i + 1))),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(question.clone())),
                            )
                            .child(label_mark),
                    )
                    .child(
                        // A ~3-line-tall box, top-aligned, matching React's `rows={3}` textarea.
                        // TextInput is single-line; this matches the textarea visually.
                        div()
                            .id(SharedString::from(format!("preview-answer-{qid}")))
                            .h(px(72.0))
                            .w_full()
                            .flex()
                            .items_start()
                            .px(px(14.0))
                            .py(px(10.0))
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(alpha(Theme::surface_base(), 0.6))
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                focus_input.read(cx).focus(window)
                            })
                            .child(div().flex_1().min_w_0().child(input)),
                    )
                    .child(
                        div().flex().justify_end().child(
                            div()
                                .text_size(px(10.0))
                                .text_color(if len > 900 {
                                    crate::theme::tw::amber_500()
                                } else {
                                    alpha(Theme::text_muted(), 0.5)
                                })
                                .child(SharedString::from(format!("{len}/{MAX_ANSWER_LEN}"))),
                        ),
                    ),
            );
            let _ = total;
        }

        let list = div()
            .relative()
            .flex_1()
            .min_h_0()
            .max_h(px(340.0))
            .child(
                div()
                    .id("preview-questions-scroll")
                    .max_h(px(340.0))
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .child(fields),
            )
            .child(crate::ui::scrollbar::div_scrollbar("preview-questions-scrollbar", &scroll));

        // Action buttons (cancel + submit), pinned at the bottom.
        let cancel_btn = {
            let this = this.clone();
            div()
                .id("preview-cancel")
                .flex_1()
                .h(px(44.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.0))
                .cursor_pointer()
                .border_1()
                .border_color(Theme::border_default())
                .hover(|s| s.bg(Theme::interactive_muted()))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(SharedString::from(crate::i18n::tr("invite.modal.cancel"))),
                )
                .on_click(move |_, _, cx| {
                    this.update(cx, |view, cx| view.close_guild_preview(cx));
                })
        };

        let submit_btn = {
            let this = this.clone();
            div().flex_1().child(
                Btn::new(
                    "preview-submit",
                    crate::i18n::tr("invite.modal.submitApplication"),
                )
                .kind(BtnKind::Default)
                .loading(loading)
                .disabled(!can_submit)
                .on_click(move |_, _, cx| {
                    this.update(cx, |view, cx| view.guild_preview_submit_application(cx));
                }),
            )
        };

        let footer = div()
            .flex_none()
            .pt(px(20.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .border_t_1()
            .border_color(alpha(Theme::border_default(), 0.5))
            .child(cancel_btn)
            .child(submit_btn);

        let right = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .min_h_0()
            .p(px(28.0))
            .child(header)
            .child(list)
            .child(footer);

        let dismiss = this.clone();
        Dialog::new("guild-application-form")
            .plain()
            .max_width(760.0)
            .on_dismiss(move |_, cx| {
                dismiss.update(cx, |view, cx| view.close_guild_preview(cx));
            })
            .child(div().flex().min_h_0().max_h(px(560.0)).child(left).child(right))
            .into_any_element()
    }
}
