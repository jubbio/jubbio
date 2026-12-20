//! The member moderation sheet (React `server/settings/ModerationSheet.tsx`): header, permission
//! card, the three action buttons, member info, roles, voice moderation and the message history.
use super::*;
use crate::theme::{alpha, tw};
use crate::ui::SimpleTooltip as _;
use gpui::Rgba;

const ADMINISTRATOR: u64 = 8;
const KICK_MEMBERS: u64 = 2;
const BAN_MEMBERS: u64 = 4;
const MANAGE_MESSAGES: u64 = 1 << 13;
const MUTE_MEMBERS: u64 = 1 << 22;
const MODERATE_MEMBERS: u64 = 1 << 40;

/// `useMemo` permissions of the sheet, derived exactly like React (`isOwner || isOwnerPerm || has(ADMINISTRATOR)`).
pub(super) struct ModPerms {
    pub timeout: bool,
    pub kick: bool,
    pub ban: bool,
    pub moderate_member: bool,
    pub mute_voice: bool,
    pub manage_video: bool,
    pub view_history: bool,
}

/// The member as the sheet shows it: the detail when it arrived, the caller's row otherwise.
#[derive(Clone)]
pub(super) struct Resolved {
    pub name: String,
    pub username: String,
    pub avatar: Option<String>,
    pub banner: Option<String>,
    pub bio: Option<String>,
    pub pronouns: Option<String>,
    pub roles: Option<Vec<(String, Option<u32>)>>,
    pub joined: Option<String>,
    pub owner: bool,
    pub presence: Option<String>,
    pub timed_out: bool,
}

fn non_empty(value: &Value) -> Option<String> {
    value.as_str().filter(|text| !text.is_empty()).map(str::to_owned)
}

pub(super) fn resolve(state: &Moderation) -> Resolved {
    let detail = &state.detail;
    let member = &state.member;
    let username = non_empty(&detail["username"]).unwrap_or_else(|| member.username.clone());
    let name = non_empty(&detail["display_name"])
        .or_else(|| non_empty(&detail["username"]))
        .or_else(|| member.display_name.clone().filter(|name| !name.is_empty()))
        .unwrap_or_else(|| member.username.clone());
    let roles = detail["roles"].as_array().map(|rows| {
        rows.iter()
            .map(|role| {
                let color = role["color"]
                    .as_u64()
                    .or_else(|| role["color"].as_str().and_then(|text| text.parse::<u64>().ok()))
                    .map(|value| value as u32);
                (role["name"].as_str().unwrap_or("").to_owned(), color)
            })
            .collect::<Vec<_>>()
    });
    Resolved {
        name,
        username,
        avatar: non_empty(&detail["avatar_url"]).or_else(|| member.avatar_url.clone().filter(|url| !url.is_empty())),
        banner: non_empty(&detail["banner_url"]),
        bio: non_empty(&detail["bio"]),
        pronouns: non_empty(&detail["pronouns"]),
        roles: roles.or_else(|| member.roles.clone()),
        joined: non_empty(&detail["guild_joined_at"]).or_else(|| member.joined_at.clone()),
        owner: detail["isOwner"].as_bool().unwrap_or(member.is_owner),
        presence: non_empty(&detail["presence"]["status"]),
        timed_out: state
            .timeout_override
            .or_else(|| detail["is_timed_out"].as_bool())
            .or(member.is_timed_out)
            .unwrap_or(false),
    }
}

/// `toLocaleDateString(lang, {year, month: 'long', day, hour, minute})`.
fn format_date(value: Option<&str>) -> String {
    use chrono::Datelike as _;
    let Some(local) = value
        .and_then(|text| chrono::DateTime::parse_from_rfc3339(text).ok())
        .map(|date| date.with_timezone(&chrono::Local))
    else {
        return crate::i18n::tr("moderation.unknown").to_owned();
    };
    let day = crate::dates::Ymd { y: local.year(), m: local.month(), d: local.day() };
    format!("{} {}", crate::dates::label(day, crate::dates::DateStyle::Long), local.format("%H:%M"))
}

fn section_title(icon_path: &'static str, text: String) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(14.0))
        .font(crate::theme::inter(FontWeight::SEMIBOLD))
        .text_color(Theme::text_secondary())
        .child(icon(icon_path, 16.0, Theme::text_tertiary()))
        .child(SharedString::from(text))
}

fn info_row(label: String, value: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .p(px(12.0))
        .rounded(px(10.0))
        .bg(alpha(Theme::surface_overlay(), 0.3))
        .border_1()
        .border_color(Theme::border_default())
        .child(div().text_size(px(14.0)).text_color(Theme::text_tertiary()).child(SharedString::from(label)))
        .child(div().text_size(px(14.0)).text_color(Theme::text_secondary()).child(value))
}

impl HomeView {
    pub(super) fn mod_perms(&self, guild: &str, target_owner: bool) -> ModPerms {
        let access = self.resolved_guild_access(guild);
        let has = |permission: u64| access.bits & ADMINISTRATOR != 0 || access.bits & permission != 0;
        let privileged = access.owner || access.owner_bypass || access.bits & ADMINISTRATOR != 0;
        let moderator = privileged || has(MODERATE_MEMBERS);
        let timeout = moderator || has(MUTE_MEMBERS);
        let kick = moderator || has(KICK_MEMBERS);
        let ban = moderator || has(BAN_MEMBERS);
        let mute_voice = privileged || has(MUTE_MEMBERS);
        ModPerms {
            timeout,
            kick,
            ban,
            moderate_member: !target_owner && (timeout || kick || ban),
            mute_voice,
            manage_video: mute_voice,
            view_history: privileged || has(MANAGE_MESSAGES),
        }
    }

    /// Live voice state of the target: the channel they sit in and whether the server muted them.
    pub(super) fn mod_voice_target(&self, guild: &str, user: i64, pending: Option<bool>) -> (Option<String>, bool) {
        let row = self.stores.voice_states.get(guild).and_then(|rows| rows.get(&user.to_string()));
        let channel = row.and_then(|row| crate::wire::id(&row["channel_id"]));
        let muted = pending.or_else(|| row.and_then(|row| row["server_mute"].as_bool())).unwrap_or(false);
        (channel, muted)
    }

    fn mod_avatar(&mut self, r: &Resolved, size: f32, text: f32, cx: &mut Context<Self>) -> AnyElement {
        self.avatar_animated(r.avatar.as_deref(), &r.name, size, text, cx)
    }

    fn mod_banner(&mut self, url: &str, width: f32, cx: &mut Context<Self>) -> AnyElement {
        // cropped to the banner's own ratio, so the rounded corners are real
        let picture = self.images.get_cover_playing(url, width as u32 * 2, 192, true, cx);
        let frame = div().w_full().h(px(96.0)).rounded(px(10.0)).overflow_hidden().bg(Theme::surface_inset());
        match picture {
            Some(picture) => frame
                .child(
                    crate::media::picture(picture, format!("mod-banner-{url}"))
                        .w(px(width))
                        .h(px(96.0))
                        .rounded(px(10.0))
                        .object_fit(gpui::ObjectFit::Cover),
                )
                .into_any_element(),
            None => frame.into_any_element(),
        }
    }

    fn mod_header(&mut self, r: &Resolved, user: i64, denied: bool, sheet_width: f32, cx: &mut Context<Self>) -> AnyElement {
        let banner = (!denied).then(|| r.banner.clone()).flatten();
        let size = if denied { 48.0 } else { 56.0 };
        let avatar = self.mod_avatar(r, size, if denied { 18.0 } else { 18.0 }, cx);
        let avatar = div()
            .relative()
            .size(px(size))
            .flex_none()
            .child(avatar)
            .when(banner.is_some(), |wrap| {
                wrap.child(crate::ui::style::ring(4.0, 0.0, size / 2.0, alpha(Theme::surface_raised(), 0.95)))
            });
        let with_banner = banner.is_some();
        let banner_element = banner.map(|url| self.mod_banner(&url, sheet_width - 32.0, cx));
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(16.0))
            .border_b_1()
            .border_color(Theme::border_default())
            .children(banner_element)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .when(with_banner, |row| row.mt(px(-28.0)).ml(px(16.0)))
                    .child(avatar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(with_banner, |col| col.mt(px(28.0)))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .text_size(px(18.0))
                                    .line_height(px(28.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_secondary())
                                    .child(div().truncate().child(SharedString::from(r.name.clone())))
                                    .when(r.owner, |title| {
                                        title.child(
                                            div().ml(px(8.0)).child(icon(
                                                "icons/solar-crown-bold-duotone.svg",
                                                20.0,
                                                tw::yellow_500(),
                                            )),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(SharedString::from(format!("@{} • {}", r.username, crate::i18n::format("moderation.memberId", &[("id", &user.to_string())])))),
                            )
                            .children(crate::profile_theme::pronouns(r.pronouns.as_deref(), Theme::text_primary())),
                    ),
            )
            .into_any_element()
    }

    /// `ModerationButton`: an icon-only 48px cell with a tooltip, tinted by the action on hover.
    #[allow(clippy::too_many_arguments)]
    fn mod_cell(
        &self,
        id: &'static str,
        path: &'static str,
        label: String,
        hover_bg: Rgba,
        hover_ink: Rgba,
        icon_ink: Option<Rgba>,
        right_border: bool,
        disabled: bool,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ink = if disabled { Theme::text_muted() } else { Theme::text_secondary() };
        let mut cell = div()
            .id(id)
            .flex_1()
            .h(px(48.0))
            .flex()
            .items_center()
            .justify_center()
            .when(right_border, |cell| cell.border_r_1().border_color(Theme::border_default()))
            .text_color(ink)
            .simple_tooltip(SharedString::from(format!("{id}-tip")), label);
        if disabled {
            cell = cell.opacity(0.5).cursor_not_allowed();
        } else {
            cell = cell
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg).text_color(hover_ink))
                .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)));
        }
        cell.child(icon(path, 20.0, icon_ink.unwrap_or(if disabled { Theme::text_muted() } else { Theme::text_secondary() })))
            .into_any_element()
    }

    fn mod_toggle_row(
        &self,
        id: &'static str,
        path: &'static str,
        title: String,
        subtitle: String,
        on: bool,
        tint: (Rgba, Rgba),
        disabled: bool,
        on_click: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (accent_ink, accent_fill) = tint;
        let mut row = div()
            .id(id)
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .p(px(12.0))
            .rounded(px(10.0))
            .border_1()
            .border_color(if on { alpha(accent_fill, 0.3) } else { Theme::border_default() })
            .bg(if on { alpha(accent_fill, 0.1) } else { alpha(Theme::surface_overlay(), 0.3) });
        if disabled {
            row = row.opacity(0.5).cursor_not_allowed();
        } else {
            row = row
                .cursor_pointer()
                .hover(move |style| {
                    style.bg(if on { alpha(accent_fill, 0.2) } else { alpha(Theme::surface_overlay(), 0.5) })
                })
                .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)));
        }
        row.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(icon(path, 20.0, if on { accent_ink } else { Theme::text_tertiary() }))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .child(SharedString::from(title)),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(Theme::text_tertiary())
                                .child(SharedString::from(subtitle)),
                        ),
                ),
        )
        .child(
            div()
                .relative()
                .w(px(40.0))
                .h(px(24.0))
                .flex_none()
                .rounded_full()
                .bg(if on { accent_fill } else { Theme::surface_inset() })
                .child(
                    div()
                        .absolute()
                        .top(px(4.0))
                        .left(px(if on { 20.0 } else { 4.0 }))
                        .size(px(16.0))
                        .rounded_full()
                        .bg(gpui::white()),
                ),
        )
        .into_any_element()
    }

    pub(super) fn member_moderation_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::i18n::{tr};
        let state = self.message_ui.moderation.as_ref()?;
        let (instance, guild, user, loading, scroll) =
            (state.instance, state.guild.clone(), state.user, state.loading, state.scroll.clone());
        let (clear_confirm, clearing) = (state.clear_confirm, state.clearing);
        let (mute_busy, video_busy, stream_busy) = (state.mute_busy, state.video_busy, state.stream_busy);
        let (pending_mute, video_off, stream_off) = (state.pending_mute, state.video_off, state.stream_off);
        let r = resolve(state);
        let perms = self.mod_perms(&guild, r.owner);
        let denied = !perms.moderate_member && !perms.view_history;
        let sheet_width = f32::from(window.viewport_size().width.min(px(500.0)));
        let header = self.mod_header(&r, user, denied, sheet_width, cx);

        let body: AnyElement = if denied {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(16.0))
                        .child(icon("icons/solar-shield-bold-duotone.svg", 64.0, Theme::text_muted()))
                        .child(
                            div()
                                .text_size(px(18.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_secondary())
                                .child(tr("moderation.accessDenied")),
                        )
                        .child(
                            div()
                                .max_w(px(384.0))
                                .text_center()
                                .text_color(Theme::text_tertiary())
                                .child(tr("moderation.accessDeniedDesc")),
                        ),
                )
                .into_any_element()
        } else if loading {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .py(px(48.0))
                .child(crate::ui::spinner("moderation-loading", 24.0, Theme::text_tertiary()))
                .into_any_element()
        } else {
            let mut top = div().flex_none().flex().flex_col();
            let mut stack = div().flex().flex_col().gap(px(12.0));
            let show_clear = r.timed_out && perms.timeout;
            let owner = r.owner;
            let timeout_label = if !perms.timeout {
                tr("moderation.mutePermRequired")
            } else if r.timed_out {
                tr("moderation.timeoutActive")
            } else {
                tr("moderation.timeoutApplyLabel")
            };
            let mut buttons = div().flex().bg(alpha(Theme::surface_overlay(), 0.7));
            buttons = buttons
                .child(self.mod_cell(
                    "mod-timeout",
                    "icons/solar-clock-circle-bold-duotone.svg",
                    timeout_label.to_owned(),
                    alpha(tw::orange_500(), 0.2),
                    tw::orange_400(),
                    None,
                    true,
                    owner || !perms.timeout,
                    |this, cx| this.open_mod_modal(ModKind::Timeout, cx),
                    cx,
                ))
                .child(self.mod_cell(
                    "mod-kick",
                    "icons/solar-user-minus-bold-duotone.svg",
                    tr(if perms.kick { "moderation.kickFromServer" } else { "moderation.kickPermRequired" }).to_owned(),
                    alpha(tw::red_500(), 0.2),
                    tw::red_400(),
                    None,
                    true,
                    owner || !perms.kick,
                    |this, cx| this.open_mod_modal(ModKind::Kick, cx),
                    cx,
                ))
                .child(self.mod_cell(
                    "mod-ban",
                    "icons/solar-forbidden-bold-duotone.svg",
                    tr(if perms.ban { "moderation.ban" } else { "moderation.banPermRequired" }).to_owned(),
                    alpha(tw::red_600(), 0.2),
                    tw::red_500(),
                    None,
                    true,
                    owner || !perms.ban,
                    |this, cx| this.open_mod_modal(ModKind::Ban, cx),
                    cx,
                ));
            if show_clear {
                buttons = buttons.child(self.mod_cell(
                    "mod-clear-timeout",
                    "icons/solar-restart-bold-duotone.svg",
                    tr("moderation.removeTimeout").to_owned(),
                    alpha(tw::orange_500(), 0.2),
                    tw::orange_400(),
                    Some(tw::green_400()),
                    false,
                    owner || clearing,
                    |this, cx| {
                        if let Some(state) = this.message_ui.moderation.as_mut() {
                            state.clear_confirm = true;
                            cx.notify();
                        }
                    },
                    cx,
                ));
            }
            stack = stack.child(buttons);
            if owner {
                stack = stack.child(
                    div()
                        .p(px(10.0))
                        .m(px(8.0))
                        .rounded(px(4.0))
                        .border_1()
                        .border_color(alpha(tw::red_500(), 0.3))
                        .bg(alpha(tw::red_500(), 0.2))
                        .text_size(px(12.0))
                        .text_color(tw::red_300())
                        .child(tr("moderation.ownerCannotModerate")),
                );
            }
            top = top.child(stack);

            // ---- scrolling part ----
            let status = r.presence.as_deref();
            let (badge_ink, badge_fill, badge_text) = match status {
                Some("online") => (tw::green_400(), tw::green_500(), tr("moderation.active")),
                Some("idle") => (tw::yellow_400(), tw::yellow_500(), tr("common.idle")),
                Some("dnd") => (tw::red_400(), tw::red_500(), tr("common.dnd")),
                _ => (tw::gray_400(), tw::gray_500(), tr("common.offline")),
            };
            let mut scrolled = div().flex().flex_col().gap(px(24.0)).py(px(24.0)).px(px(24.0));
            // "About" lives inside the scrolling part, above the member info.
            if let Some(bio) = &r.bio {
                scrolled = scrolled.child(
                    div()
                        .child(
                            div()
                                .mb(px(8.0))
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_secondary())
                                .child(tr("dm.tabAbout")),
                        )
                        .child(
                            div()
                                .p(px(12.0))
                                .rounded(px(10.0))
                                .border_1()
                                .border_color(Theme::border_default())
                                .bg(alpha(Theme::surface_overlay(), 0.3))
                                .text_size(px(14.0))
                                .text_color(Theme::text_tertiary())
                                .child(SharedString::from(bio.clone())),
                        ),
                );
            }
            scrolled = scrolled.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(section_title(
                            "icons/solar-users-group-rounded-bold-duotone.svg",
                            tr("moderation.memberInfo").to_owned(),
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .child(info_row(tr("moderation.joinDate").to_owned(), format_date(r.joined.as_deref())))
                                .child(info_row(
                                    tr("moderation.statusLabel").to_owned(),
                                    div()
                                        .px(px(8.0))
                                        .py(px(2.0))
                                        .rounded(px(6.0))
                                        .border_1()
                                        .border_color(alpha(badge_fill, 0.3))
                                        .bg(alpha(badge_fill, 0.2))
                                        .text_size(px(12.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(badge_ink)
                                        .child(badge_text),
                                )),
                        ),
                );
            if let Some(roles) = r.roles.as_ref().filter(|roles| !roles.is_empty()) {
                scrolled = scrolled.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(section_title(
                            "icons/solar-shield-bold-duotone.svg",
                            crate::i18n::format("moderation.roles", &[("count", &roles.len().to_string())]),
                        ))
                        .child(div().flex().flex_wrap().gap(px(8.0)).children(roles.iter().map(|(name, color)| {
                            let dot = match color {
                                Some(value) if *value > 0 => gpui::rgb(*value),
                                _ => tw::slate_400(),
                            };
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .px(px(12.0))
                                .py(px(8.0))
                                .rounded(px(10.0))
                                .border_1()
                                .border_color(Theme::border_default())
                                .bg(alpha(Theme::surface_overlay(), 0.3))
                                .child(div().size(px(12.0)).rounded_full().bg(dot))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .text_color(Theme::text_secondary())
                                        .child(SharedString::from(name.clone())),
                                )
                        }))),
                );
            }
            let (voice_channel, muted) = self.mod_voice_target(&guild, user, pending_mute);
            if voice_channel.is_some() && perms.mute_voice && !owner {
                let mut voice = div()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(section_title(
                        "icons/solar-microphone-bold-duotone.svg",
                        tr("voice.roomModeration").to_owned(),
                    ))
                    .child(
                        div()
                            .mt(px(-8.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_tertiary())
                            .child(tr("voice.modRestrictionNote")),
                    );
                let mut rows = div().flex().flex_col().gap(px(8.0));
                rows = rows.child(self.mod_toggle_row(
                    "mod-toggle-mute",
                    "icons/solar-microphone-bold-duotone.svg",
                    tr("moderation.serverMute").to_owned(),
                    tr(if muted { "moderation.mutedByMod" } else { "moderation.noModRestriction" }).to_owned(),
                    muted,
                    (tw::red_400(), tw::red_500()),
                    mute_busy || owner,
                    |this, cx| this.mod_toggle_voice(VoiceToggle::Mute, cx),
                    cx,
                ));
                if perms.manage_video {
                    rows = rows
                        .child(self.mod_toggle_row(
                            "mod-toggle-video",
                            "icons/solar-videocamera-record-bold-duotone.svg",
                            tr("moderation.cameraBlock").to_owned(),
                            tr(if video_off { "moderation.cameraBlockedByMod" } else { "moderation.noModRestriction" })
                                .to_owned(),
                            video_off,
                            (tw::orange_400(), tw::orange_500()),
                            video_busy || owner,
                            |this, cx| this.mod_toggle_voice(VoiceToggle::Video, cx),
                            cx,
                        ))
                        .child(self.mod_toggle_row(
                            "mod-toggle-stream",
                            "icons/solar-monitor-bold-duotone.svg",
                            tr("moderation.screenShareBlock").to_owned(),
                            tr(if stream_off {
                                "moderation.screenShareBlockedByMod"
                            } else {
                                "moderation.noModRestriction"
                            })
                            .to_owned(),
                            stream_off,
                            (tw::purple_400(), tw::purple_500()),
                            stream_busy || owner,
                            |this, cx| this.mod_toggle_voice(VoiceToggle::Stream, cx),
                            cx,
                        ));
                }
                voice = voice.child(rows);
                scrolled = scrolled.child(voice);
            }
            if perms.view_history {
                scrolled = scrolled.child(self.mod_history_section(&guild, &scroll, window, cx));
            }
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(top)
                .child(
                    div()
                        .id("moderation-sheet-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&scroll)
                        .child(scrolled),
                )
                .into_any_element()
        };

        let width = window.viewport_size().width.min(px(500.0));
        let close = div()
            .id("message-moderation-close")
            .absolute()
            .right(px(16.0))
            .top(px(16.0))
            .size(px(16.0))
            .opacity(0.7)
            .cursor_pointer()
            .hover(|style| style.opacity(1.0))
            .child(icon("icons/lucide-x.svg", 16.0, Theme::text_secondary()))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.message_ui.moderation.as_ref().is_some_and(|state| state.instance == instance && !state.busy) {
                    this.message_ui.moderation = None;
                    cx.notify();
                }
            }));
        let sheet = gpui::deferred(
            div()
                .absolute()
                .inset_0()
                .child(
                    div()
                        .id("message-moderation-backdrop")
                        .absolute()
                        .inset_0()
                        .bg(alpha(tw::black(), 0.5))
                        .occlude()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this
                                .message_ui
                                .moderation
                                .as_ref()
                                .is_some_and(|state| state.instance == instance && !state.busy)
                            {
                                this.message_ui.moderation = None;
                                cx.notify();
                            }
                        })),
                )
                .child(
                    div()
                        .id("message-moderation-sheet")
                        // a deferred draw leaves the root's text style behind: restate Inter
                        .font(crate::theme::inter(FontWeight::NORMAL))
                        .absolute()
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .w(width)
                        .flex()
                        .flex_col()
                        .bg(Theme::surface_raised())
                        .border_l_1()
                        .border_color(Theme::border_default())
                        .occlude()
                        .child(header)
                        .child(body)
                        .child(close),
                ),
        )
        .with_priority(220);
        let modal = self.mod_modal_dialog(cx);
        let confirm = clear_confirm.then(|| self.mod_clear_dialog(&r.name, clearing, cx));
        Some(
            div()
                .absolute()
                .inset_0()
                .child(sheet)
                .children(modal)
                .children(confirm)
                .into_any_element(),
        )
    }
}

/// The three live voice restrictions of the sheet.
#[derive(Clone, Copy)]
pub(super) enum VoiceToggle {
    Mute,
    Video,
    Stream,
}
