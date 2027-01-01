//! The server-invite dialog (`components/app/InviteModal.tsx`, `openInviteModal`): fetched by
//! code, it shows the guild splash / banner / avatar / counts and joins the server. The global link
//! handler routes Jubbio invite links here instead of the leave-site warning.
//!
//! Application-required invites are handed to the existing guild-preview application form (the
//! invite join response carries the questions); React keeps that form inside the invite card.
use crate::app_api::{ApiError, AppApi};
use crate::home::HomeView;
use crate::rest::guilds::JoinRequirements;
use crate::rest::invites::{GetInviteByCodeResponse, InviteWithGuildGuild, JoinGuildByInviteCodeResponse};
use crate::rest::types::discovery::DiscoveryGuild;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{div, img, prelude::*, px, AnyElement, BoxShadow, Context, ObjectFit, SharedString, Window};

/// Open/close + transient state of the invite dialog. A late response for an older code is dropped.
pub struct InviteModalState {
    pub code: String,
    pub loading: bool,
    pub data: Option<GetInviteByCodeResponse>,
    pub error: Option<String>,
    pub joining: bool,
    pub join_error: Option<String>,
    requirements: Option<JoinRequirements>,
    pub epoch: u64,
}

fn tr(key: &'static str) -> String {
    crate::i18n::tr(key).to_owned()
}

/// React maps the API failure to a readable invite message.
fn invite_error(error: &ApiError) -> String {
    match error.code.as_deref() {
        Some("INSTANCE_NOT_FOUND") => return tr("invite.modal.instanceNotFound"),
        Some("INSTANCE_UNAVAILABLE") => return tr("invite.modal.instanceUnavailable"),
        _ => {}
    }
    match error.status {
        Some(404) => tr("invite.modal.inviteCodeInvalid"),
        Some(403) => tr("invite.modal.inviteAccessDenied"),
        _ => {
            if error.message.trim().is_empty() {
                tr("invite.modal.inviteCodeNotFound")
            } else {
                error.message.clone()
            }
        }
    }
}

/// React `guildInitials`: the first letters of the first two words, uppercased.
fn guild_initials(name: &str) -> String {
    name.split_whitespace()
        .filter(|word| !word.is_empty())
        .take(2)
        .filter_map(|word| word.chars().next())
        .collect::<String>()
        .to_uppercase()
}

fn discovery_guild(guild: &InviteWithGuildGuild) -> DiscoveryGuild {
    DiscoveryGuild {
        id: guild.id.clone(),
        name: guild.name.clone(),
        description: guild.description.clone(),
        avatar_url: guild.avatar_url.clone(),
        banner_url: guild.banner_url.clone(),
        discovery_splash_url: guild.splash_url.clone(),
        member_count: guild.member_count,
        online_count: guild.online_count,
        ..DiscoveryGuild::default()
    }
}

fn modal_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: alpha(tw::black(), 0.4).into(),
        offset: gpui::point(px(0.0), px(25.0)),
        blur_radius: px(50.0),
        spread_radius: px(-12.0),
    }]
}

fn gradient() -> gpui::Background {
    gpui::linear_gradient(
        135.0,
        gpui::linear_color_stop(Theme::surface_overlay(), 0.0),
        gpui::linear_color_stop(Theme::surface_base(), 1.0),
    )
}

impl HomeView {
    /// Opens the invite dialog for a code (the global link handler / `openInviteModal`).
    pub(crate) fn open_invite_modal(&mut self, code: String, cx: &mut Context<Self>) {
        self.open_invite_result(code, None, cx);
    }

    // A message card or a pasted invite can already have a join reply. Fetch only
    // the missing display metadata, then continue without posting a second join.
    pub(crate) fn open_invite_result(
        &mut self,
        code: String,
        application: Option<JoinGuildByInviteCodeResponse>,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let epoch = crate::navigation::next_request_epoch();
        let generation = self.realtime.generation;
        self.invite_modal = Some(InviteModalState {
            code: code.clone(),
            loading: true,
            data: None,
            error: None,
            joining: false,
            join_error: None,
            requirements: None,
            epoch,
        });
        cx.notify();

        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            crate::rest::invites::get_invite_by_code(&api, &code)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                let Some(state) = this.invite_modal.as_mut().filter(|state| state.epoch == epoch) else {
                    return;
                };
                state.loading = false;
                match result {
                    Ok(data) => match data.guild.as_ref() {
                        Some(guild) if !guild.id.is_empty() => {
                            if let Some(reply) = application {
                                if reply.guild_id.as_deref().is_some_and(|id| !id.is_empty() && id != guild.id) {
                                    state.error = Some(tr("invite.modal.inviteCodeInvalid"));
                                } else {
                                    this.open_guild_application(discovery_guild(guild), reply, cx);
                                }
                            } else {
                                state.data = Some(data);
                            }
                        }
                        Some(_) => state.error = Some(tr("invite.modal.serverInfoMissing")),
                        None => state.error = Some(tr("invite.modal.serverInfoNotFound")),
                    },
                    Err(error) => state.error = Some(invite_error(&error)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn close_invite_modal(&mut self, cx: &mut Context<Self>) {
        if self.invite_modal.take().is_some() {
            cx.notify();
        }
    }

    /// Presses "Sunucuya Katıl" (React `handleJoin`): join by code, then navigate (or hand an
    /// application-required invite to the preview's application form).
    pub(crate) fn invite_join(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.invite_modal.as_ref() else {
            return;
        };
        if state.joining {
            return;
        }
        let Some(guild) = state.data.as_ref().and_then(|data| data.guild.clone()) else {
            return;
        };
        let code = state.code.clone();
        let epoch = state.epoch;
        let generation = self.realtime.generation;
        if !self.guard_moderation(crate::moderation_ui::Action::GuildJoin, Some(&guild.id), cx) { return; }
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        if let Some(state) = self.invite_modal.as_mut() {
            state.joining = true;
            state.join_error = None;
            state.requirements = None;
        }
        cx.notify();

        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            crate::rest::invites::join_guild_by_invite_code(&api, &code)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation || this.invite_modal.as_ref().map(|state| state.epoch) != Some(epoch) {
                    return;
                }
                match result {
                    Ok(response) => {
                        if response.application_required == Some(true) {
                            this.open_guild_application(discovery_guild(&guild), response, cx);
                            cx.notify();
                            return;
                        }
                        let guild_id = response.guild_id.filter(|id| !id.is_empty()).unwrap_or(guild.id.clone());
                        this.invite_modal = None;
                        this.navigate_to_joined_guild(guild_id, 0, cx);
                        cx.notify();
                    }
                    Err(error) => {
                        if let Some(notice) = JoinRequirements::from_error(&error) {
                            if let Some(state) = this.invite_modal.as_mut() {
                                state.joining = false;
                                state.requirements = Some(notice);
                            }
                            cx.notify();
                            return;
                        }
                        let already = {
                            let message = error.message.to_lowercase();
                            message.contains(&crate::i18n::tr("discover.alreadyMember").to_lowercase()) || message.contains("already a member")
                        };
                        if already {
                            this.invite_modal = None;
                            this.navigate_to_joined_guild(guild.id.clone(), 0, cx);
                            cx.notify();
                            return;
                        }
                        if let Some(state) = this.invite_modal.as_mut() {
                            state.joining = false;
                            // `err.response.data.error || err.message || t('invite.modal.joinFailed')`
                            state.join_error = Some(if error.message.trim().is_empty() { tr("invite.modal.joinFailed") } else { error.message.clone() });
                        }
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub(crate) fn invite_modal_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.settings_open() {
            return None;
        }
        let (loading, error, data, joining, join_error) = {
            let state = self.invite_modal.as_ref()?;
            (
                state.loading,
                state.error.clone(),
                state.data.clone(),
                state.joining,
                state.join_error.clone(),
            )
        };
        let guild = data.as_ref().and_then(|d| d.guild.as_ref()).cloned();
        let loaded = guild.is_some();
        let width = if loaded { 1152.0 } else { 384.0 };
        let max_h = window.viewport_size().height * 0.8;
        // Splash crop aspect = the card's own box (overlay p16, 80% height) so `Cover` paints
        // exactly at the element bounds and its corner radius lands on the visible corners.
        let cover_w = ((f32::from(window.viewport_size().width) - 32.0).min(1152.0).max(1.0)) as u32;
        let cover_h = f32::from(max_h).max(1.0) as u32;

        let mut card = div().w_full().rounded(px(24.0)).overflow_hidden().shadow(modal_shadow());

        if loaded {
            card = card.h(max_h);
        } else {
            card = card.bg(gradient());
        }

        if loading {
            card = card
                .px(px(24.0))
                .py(px(48.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .child(crate::ui::spinner("invite-loading", 32.0, Theme::text_tertiary()))
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(tr("invite.modal.serverInviteLoading"))),
                );
        } else if let Some(error) = error {
            let close = cx.entity();
            card = card
                .px(px(24.0))
                .py(px(40.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .text_center()
                .child(
                    div()
                        .size(px(56.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(alpha(tw::red_500(), 0.15))
                        .child(icon("icons/lucide-x.svg", 28.0, tw::red_400())),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(Theme::text_primary())
                        .child(SharedString::from(tr("invite.modal.inviteInvalid"))),
                )
                .child(
                    div()
                        .max_w(px(320.0))
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(Theme::text_tertiary())
                        .child(SharedString::from(error)),
                )
                .child(
                    div()
                        .id("invite-error-close")
                        .mt(px(8.0))
                        .h(px(36.0))
                        .px(px(24.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(12.0))
                        .bg(alpha(Theme::surface_inset(), 0.4))
                        .border_1()
                        .border_color(Theme::border_subtle())
                        .cursor_pointer()
                        .text_size(px(14.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(Theme::text_secondary())
                        .hover(|style| style.bg(alpha(Theme::surface_inset(), 0.7)))
                        .child(SharedString::from(tr("invite.modal.close")))
                        .on_click(move |_, _, cx| {
                            close.update(cx, |this, cx| this.close_invite_modal(cx));
                        }),
                );
        } else if let Some(guild) = guild {
            let already_member = self
                .data()
                .is_some_and(|data| data.guilds.iter().any(|g| g.id == guild.id));
            let instance_name = data.as_ref().and_then(|d| d.instance_name.clone()).filter(|n| !n.trim().is_empty());
            let splash = guild
                .splash_url
                .as_deref()
                .filter(|url| url.starts_with("http"))
                .and_then(|url| self.images.get_cover(url, cover_w, cover_h, cx));
            let banner = guild
                .banner_url
                .as_deref()
                .filter(|url| url.starts_with("http"))
                .and_then(|url| self.images.get_cover(url, 320, 128, cx));
            let avatar = guild
                .avatar_url
                .as_deref()
                .filter(|url| url.starts_with("http"))
                .and_then(|url| self.images.get_cover(url, 80, 80, cx));

            // GPUI clips with a plain rectangle (no rounded ContentMask): a radius only lands on the
            // image's own paint quad, and `Cover` makes that quad larger than the element. So rounded
            // images use `Fill` (or `Cover` with a crop matching the box) + their own corner radii,
            // like the discover/store cards.
            let background = match splash {
                Some(picture) => div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .child(
                        img(picture)
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .rounded(px(24.0)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .rounded(px(24.0))
                            .bg(alpha(tw::black(), 0.4)),
                    ),
                None => div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(px(24.0))
                    .bg(gradient()),
            };

            let banner_element = {
                let base = div()
                    .relative()
                    .w_full()
                    .h(px(128.0))
                    .overflow_hidden()
                    .rounded_tl(px(23.0))
                    .rounded_tr(px(23.0));
                let base = match banner {
                    Some(picture) => base.child(
                        img(picture)
                            .size_full()
                            .object_fit(ObjectFit::Fill)
                            .rounded_tl(px(23.0))
                            .rounded_tr(px(23.0)),
                    ),
                    None => base.bg(gpui::linear_gradient(
                        135.0,
                        gpui::linear_color_stop(alpha(Theme::surface_inset(), 0.5), 0.0),
                        gpui::linear_color_stop(alpha(Theme::surface_raised(), 0.5), 1.0),
                    )),
                };
                base.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded_tl(px(23.0))
                        .rounded_tr(px(23.0))
                        .bg(gpui::linear_gradient(
                            180.0,
                            gpui::linear_color_stop(alpha(Theme::surface_raised(), 0.0), 0.0),
                            gpui::linear_color_stop(alpha(Theme::surface_raised(), 0.8), 1.0),
                        )),
                )
            };

            let avatar_element = div()
                .flex()
                .justify_center()
                .mt(px(-44.0))
                .child(
                    div()
                        .size(px(80.0))
                        .rounded_full()
                        .border(px(3.0))
                        .border_color(Theme::surface_raised())
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(gpui::linear_gradient(
                            135.0,
                            gpui::linear_color_stop(Theme::surface_inset(), 0.0),
                            gpui::linear_color_stop(Theme::surface_overlay(), 1.0),
                        ))
                        .when_some(avatar, |element, picture| {
                            element.child(
                                img(picture)
                                    .size_full()
                                    .object_fit(ObjectFit::Fill)
                                    .rounded_full(),
                            )
                        })
                        .when(avatar_none(&guild), |element| {
                            element.child(
                                div()
                                    .text_size(px(18.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(guild_initials(&guild.name))),
                            )
                        }),
                );

            let mut info = div()
                .px(px(24.0))
                .pt(px(12.0))
                .pb(px(24.0))
                .flex()
                .flex_col()
                .items_center()
                .text_center()
                .child(
                    div()
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(Theme::text_primary())
                        .child(SharedString::from(guild.name.clone())),
                );
            if let Some(instance) = instance_name {
                info = info.child(
                    div()
                        .mt(px(4.0))
                        .h(px(20.0))
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .rounded(px(6.0))
                        .bg(alpha(Theme::accent_primary(), 0.1))
                        .child(icon("icons/lucide-globe.svg", 12.0, Theme::accent_primary()))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(Theme::accent_primary())
                                .child(SharedString::from(instance)),
                        ),
                );
            }
            if let Some(description) = guild.description.as_deref().filter(|d| !d.trim().is_empty()) {
                info = info.child(
                    div()
                        .mt(px(4.0))
                        .max_h(px(40.0))
                        .overflow_hidden()
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .text_color(Theme::text_tertiary())
                        .child(SharedString::from(description.to_owned())),
                );
            }

            let mut counts = div().mt(px(10.0)).flex().items_center().gap(px(12.0));
            if guild.online_count > 0 {
                counts = counts.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().size(px(8.0)).rounded_full().bg(tw::emerald_400()))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(Theme::text_tertiary())
                                .child(SharedString::from(format!(
                                    "{} {}",
                                    guild.online_count,
                                    tr("invite.modal.online")
                                ))),
                        ),
                );
            }
            if guild.member_count > 0 {
                counts = counts.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().size(px(8.0)).rounded_full().bg(Theme::surface_inset()))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(Theme::text_tertiary())
                                .child(SharedString::from(format!(
                                    "{} {}",
                                    guild.member_count,
                                    tr("invite.modal.members")
                                ))),
                        ),
                );
            }
            info = info.child(counts);

            if already_member {
                let go = cx.entity();
                let guild_id = guild.id.clone();
                info = info
                    .child(
                        div()
                            .mt(px(8.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .child(icon("icons/solar-check-circle-bold.svg", 14.0, tw::emerald_400()))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(tw::emerald_400())
                                    .child(SharedString::from(tr("invite.modal.alreadyMember"))),
                            ),
                    )
                    .child(
                        div()
                            .id("invite-go-server")
                            .mt(px(16.0))
                            .w_full()
                            .h(px(40.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(12.0))
                            .bg(alpha(Theme::surface_inset(), 0.6))
                            .border_1()
                            .border_color(Theme::border_subtle())
                            .cursor_pointer()
                            .text_size(px(14.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(Theme::text_primary())
                            .hover(|style| style.bg(alpha(Theme::surface_inset(), 0.85)))
                            .child(SharedString::from(tr("invite.modal.goToServer")))
                            .on_click(move |_, _, cx| {
                                let guild_id = guild_id.clone();
                                go.update(cx, |this, cx| {
                                    this.close_invite_modal(cx);
                                    this.navigate_to_joined_guild(guild_id, 0, cx);
                                });
                            }),
                    );
            } else {
                let mut join = div()
                    .id("invite-join")
                    .mt(px(16.0))
                    .w_full()
                    .h(px(40.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .rounded(px(12.0))
                    .bg(Theme::accent_primary())
                    .text_size(px(14.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(Theme::text_on_accent());
                if joining {
                    join = join.opacity(0.5).child(crate::ui::spinner(
                        "invite-join-spinner",
                        16.0,
                        Theme::text_on_accent(),
                    ));
                } else {
                    join = join
                        .cursor_pointer()
                        .hover(|style| style.bg(alpha(Theme::accent_primary(), 0.9)))
                        .on_click(cx.listener(|this, _, _, cx| this.invite_join(cx)));
                }
                join = join.child(SharedString::from(if joining {
                    tr("invite.modal.joining")
                } else {
                    tr("invite.modal.joinServer")
                }));
                let notice = self.invite_modal.as_ref().and_then(|state| state.requirements.as_ref());
                info = info.children(notice.map(|n| n.panel(cx).mt(px(12.)))).child(join);
                if let Some(error) = join_error {
                    info = info.child(
                        div()
                            .mt(px(8.0))
                            .text_size(px(12.0))
                            .text_color(tw::red_400())
                            .child(SharedString::from(error)),
                    );
                }
            }

            let inner = div()
                .id("invite-info")
                .max_h(max_h - px(48.))
                .overflow_y_scroll()
                .w(px(320.0))
                .rounded(px(24.0))
                .p(px(1.0))
                .bg(gpui::linear_gradient(
                    135.0,
                    gpui::linear_color_stop(alpha(Theme::border_strong(), 0.4), 0.0),
                    gpui::linear_color_stop(alpha(Theme::border_strong(), 0.0), 1.0),
                ))
                .child(
                    div()
                        .rounded(px(23.0))
                        .overflow_hidden()
                        // Opaque: GPUI has no backdrop blur and a translucent card let the splash
                        // read through the content.
                        .bg(Theme::surface_raised())
                        .child(banner_element)
                        .child(avatar_element)
                        .child(info),
                );

            card = card.child(background).child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(px(24.0))
                    .child(inner),
            );
        }

        let view = cx.entity();
        Some(
            crate::ui::dialog::Dialog::new("invite-modal")
                .bare()
                .max_width(width)
                .priority(215)
                .dismiss_on_click()
                .on_dismiss(move |_, cx| view.update(cx, |this, cx| this.close_invite_modal(cx)))
                .child(card)
                .into_any_element(),
        )
    }
}

/// Whether the guild has no avatar image (the initials fallback).
fn avatar_none(guild: &InviteWithGuildGuild) -> bool {
    !guild.avatar_url.as_deref().is_some_and(|url| url.starts_with("http"))
}
