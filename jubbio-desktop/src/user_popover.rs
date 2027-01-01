//! `UserDetailsPopover` (React `components/app/UserDetailsPopover.tsx`, Slint `user_popover.slint`):
//! the 320px card that opens beside a member, an author or a mention - banner, avatar with the
//! presence ring, name and handle with the friend buttons, badges, mutual friends, the bio and a
//! quick message field. Clicking the avatar opens the full profile modal.
use crate::app_api::{AppApi, DMParticipant};
use crate::profile_store::member_role_id;
use crate::profile_theme::Palette;
use crate::home::HomeView;
use crate::input::{Submit, TextInput};
use crate::rest::badge::UserBadge;
use crate::rest::friends::MutualFriendItem;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use crate::ui::presence::centered_presence_badge;
use crate::ui::{GifHover, SimpleTooltip};
use gpui::{
    div, img, point, prelude::*, px, AnyElement, Bounds, Context, Entity, FontWeight, ObjectFit,
    Pixels, SharedString, Window,
};

const CARD_WIDTH: f32 = 320.0;
const CARD_RADIUS: f32 = 16.0;

#[cfg(test)]
mod tests;

pub struct UserPopoverState {
    pub user_id: i64,
    pub is_self: bool,
    pub member_guild: Option<String>,
    /// Anchor rectangle in window coordinates (the clicked member row / author).
    pub anchor: Bounds<Pixels>,
    pub badges_loading: bool,
    pub badges: Vec<UserBadge>,
    pub mutual_loading: bool,
    pub mutual: Vec<MutualFriendItem>,
    pub bio_expanded: bool,
    pub sending: bool,
    pub message: Entity<TextInput>,
    pub(crate) status_editor: Option<(Entity<TextInput>, String)>,
}

impl HomeView {
    pub(crate) fn open_member_popover(&mut self, user_id: i64, is_self: bool, anchor: Bounds<Pixels>, cx: &mut Context<Self>) {
        // in a server the popover is always the member's (roles, join dates, server profile)
        self.open_user_popover(user_id, is_self, anchor, cx);
    }

    /// Opens the popover for `user_id` beside `anchor` and loads the badges and mutual friends.
    pub(crate) fn open_user_popover(&mut self, user_id: i64, is_self: bool, anchor: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.data().is_none() { return; }
        let person = self.participant_from_any(user_id);
        let name = person.as_ref().map(|p| p.username.clone()).unwrap_or_default();
        // React: `text-xs text-text-secondary placeholder-text-muted`; on a profile theme the field takes
        // the theme's readable tone for the bottom of the card instead of the app tokens.
        let palette = Palette::new(person.as_ref().and_then(|p| p.profile_theme.as_deref())).at(0.92);
        let (ink, muted) = (palette.secondary(), palette.muted());
        let message = cx.new(|cx| {
            let mut input = TextInput::new(
                crate::i18n::format("userDetailsPopover.sendMessageTo", &[("username", &name)]),
                false,
                cx,
            )
            .with_text_size(12.0)
            .with_colors(ink, muted);
            input.set_text("", cx);
            input
        });
        cx.subscribe(&message, |this, _, _: &Submit, cx| this.send_popover_message(cx)).detach();
        let is_friend = self.data().is_some_and(|data| data.friends.iter().any(|f| f.friend_id == user_id && !f.is_blocked));
        // React passes the open server as `guildId`: the popover shows the member's roles and dates and loads them
        let guild = match self.active_route() {
            crate::navigation::Route::Guild(guild, _) | crate::navigation::Route::GuildOrientation(guild, _) => Some(guild),
            _ => None,
        };
        self.close_status_emoji_picker(true, cx);
        self.user_popover = Some(UserPopoverState {
            user_id,
            is_self,
            member_guild: guild.clone(),
            anchor,
            badges_loading: true,
            badges: Vec::new(),
            mutual_loading: is_friend && !is_self,
            mutual: Vec::new(),
            bio_expanded: false,
            sending: false,
            message,
            status_editor: None,
        });
        cx.notify();
        let mut sections = vec![crate::profile_store::Section::Badges];
        if let Some(guild) = guild {
            // A freshly loaded sidebar may include changes missed while disconnected.
            // A mismatch asks the server for a fresh card, never overwrites one with a row.
            if let Some(member) = self.visible_member(&guild, user_id) {
                let ids = self.popover_member_role_ids(&guild, user_id);
                if ids.len() != member.role_ids.len() || member.role_ids.iter().any(|id| !ids.contains(id)) {
                    self.stores.profiles.recheck_member(user_id, &guild);
                }
            }
            sections.push(crate::profile_store::Section::MemberDetails(guild));
        }
        if is_friend && !is_self { sections.push(crate::profile_store::Section::Friends); }
        self.ensure_profile_sections(user_id, sections, cx);
    }

    pub(crate) fn close_user_popover(&mut self, cx: &mut Context<Self>) {
        if self.user_popover.take().is_some() {
            self.close_status_emoji_picker(true, cx);
            cx.notify();
        }
    }

    pub(crate) fn edit_popover_status(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.user_popover.as_ref().is_some_and(|state| state.is_self)
            || !self.guard_moderation(crate::moderation_ui::Action::ProfileEdit, None, cx)
        {
            return;
        }
        let status = self.self_custom_status().unwrap_or_default();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(crate::i18n::tr("userProfileMenu.customStatusPlaceholder"), false, cx)
                .with_max_len(128)
                .with_text_size(12.0);
            input.set_text(status["text"].as_str().unwrap_or_default(), cx);
            input
        });
        cx.subscribe(&input, |_, _, _: &crate::input::Edited, cx| cx.notify()).detach();
        cx.subscribe(&input, |this, _, _: &Submit, cx| this.submit_popover_status(cx)).detach();
        cx.subscribe(&input, |this, _, _: &crate::input::Cancel, cx| this.cancel_popover_status(cx)).detach();
        input.read(cx).focus(window);
        if let Some(state) = self.user_popover.as_mut() {
            state.status_editor = Some((input, status["emoji"].as_str().unwrap_or_default().to_owned()));
        }
        cx.notify();
    }

    pub(crate) fn cancel_popover_status(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.user_popover.as_mut() {
            state.status_editor = None;
        }
        self.close_status_emoji_picker(true, cx);
        cx.notify();
    }

    pub(crate) fn submit_popover_status(&mut self, cx: &mut Context<Self>) {
        let Some((input, emoji)) = self.user_popover.as_ref().filter(|state| state.is_self)
            .and_then(|state| state.status_editor.clone()) else { return };
        if self.commit_profile_status_draft(&input, &emoji, cx) {
            self.cancel_popover_status(cx);
        }
    }

    /// The quick message: opens (or creates) the DM and posts the text, then closes the popover.
    fn send_popover_message(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.user_popover.as_mut() else { return };
        let text = state.message.read(cx).text().trim().to_owned();
        if state.is_self || text.is_empty() || state.sending {
            return;
        }
        state.sending = true;
        let user_id = state.user_id;
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        cx.notify();
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            let channel = crate::rest::dm::get_dm_channel_by_user_id(&api, user_id)?;
            let payload = crate::rest::dm::SendDMToChannelPayload { content: text, ..Default::default() };
            crate::rest::dm::send_dm_to_channel(&api, &channel.channel_id, &payload)?;
            Ok::<_, crate::app_api::ApiError>(())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if result.is_ok() {
                    this.user_popover = None;
                } else if let Some(state) = this.user_popover.as_mut() {
                    state.sending = false;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The popover overlay: `None` when closed.
    pub(crate) fn user_popover_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (user_id, is_self, anchor, badges_loading, badges, mutual_loading, mutual, bio_expanded, sending, message) = {
            let s = self.user_popover.as_ref()?;
            (
                s.user_id,
                s.is_self,
                s.anchor,
                s.badges_loading,
                s.badges.clone(),
                s.mutual_loading,
                s.mutual.clone(),
                s.bio_expanded,
                s.sending,
                s.message.clone(),
            )
        };
        let person: DMParticipant = self.participant_from_any(user_id)?;
        let palette = Palette::new(person.profile_theme.as_deref());
        let friend = self.dm_friend_state(&person);
        // the member detail can bring the profile theme after the card opened: keep the message field in its tones
        {
            let field = palette.at(0.92);
            let (ink, muted) = (field.secondary(), field.muted());
            message.update(cx, |input, _| input.set_colors(ink, muted));
        }
        let is_bot = person.is_bot == Some(true);
        // member details of the open server (React `data.roles`, `guild_joined_at`, `account_created_at`)
        let guild = self.user_popover.as_ref().and_then(|state| state.member_guild.clone());
        let (member_roles, guild_joined, account_created) = guild.as_ref().and_then(|guild| {
            let profile = self.stores.profiles.users.get(&user_id)?;
            let roles: Vec<(String, String, Option<gpui::Rgba>)> = profile.member_details.get(guild)
                .and_then(|detail| detail["roles"].as_array())
                .map(|rows| rows.iter().filter_map(|row| {
                    Some((member_role_id(row).unwrap_or_default(), row["name"].as_str()?.to_owned(), role_ink(&row["color"])))
                }).collect())
                .unwrap_or_default();
            let (joined, created) = profile.dates.get(guild).cloned().unwrap_or_default();
            Some((roles, joined, created))
        }).unwrap_or_default();
        // `data.isOwner`: the server owner (member detail, else the READY row)
        let is_server_owner = guild.as_ref().is_some_and(|guild| {
            self.stores.profiles.users.get(&user_id).and_then(|p| p.member_details.get(guild)).is_some_and(|detail| detail["isOwner"] == true)
                || self.guild_rows.get(guild).and_then(|row| crate::wire::id(&row["owner_id"])).is_some_and(|owner| owner == user_id.to_string())
        });
        // MANAGE_ROLES (1 << 41); the owner and administrators pass `guild_permission`
        let can_manage_roles = guild.as_ref().is_some_and(|guild| self.guild_permission(guild, 1u64 << 41));
        let name = if person.display_name.is_empty() { person.username.clone() } else { person.display_name.clone() };
        let name_key = format!("popover-name-{user_id}");
        let name_label = if let Some(guild) = guild.as_deref() {
            let detail = self.stores.profiles.users.get(&user_id).and_then(|p| p.member_details.get(guild));
            let member = self.visible_member(guild, user_id);
            let ids = if detail.is_some_and(|row| row["roles"].is_array()) {
                self.popover_member_role_ids(guild, user_id)
            } else {
                member.map(|m| m.role_ids.clone()).unwrap_or_default()
            };
            let hovered = crate::ui::gif::hovered(&name_key);
            let label = self.guild_role_name(guild, user_id, name.clone(), &ids, hovered);
            let fallback = if self.stores.guild_roles.get(guild).is_some_and(|roles| !roles.is_empty()) {
                None
            } else if let Some(row) = detail.filter(|row| row["roles"].is_array()) {
                crate::server::member_role_color(row, &Default::default())
            } else {
                member.and_then(|m| m.color)
            };
            div().id(SharedString::from(name_key.clone())).gif_hover(name_key)
                .min_w_0().truncate().when_some(fallback, |el, color| el.text_color(gpui::rgb(color)))
                .child(label).into_any_element()
        } else {
            crate::name_style::name(user_id, name.clone())
        };
        let status = self
            .stores
            .presence
            .get(&user_id.to_string())
            .and_then(|row| row["status"].as_str().map(str::to_owned))
            .or_else(|| person.presence.as_ref().map(|p| p.status.clone()));
        let presence = match status.as_deref() {
            Some("online" | "mobile" | "streaming") => 1,
            Some("idle") => 2,
            Some("dnd") => 3,
            _ => 0,
        };
        let mobile = person.presence.as_ref().is_some_and(|p| p.mobile_online == Some(true));
        let themed = palette.themed;
        let frame_width = 3.0;
        let inner_radius = CARD_RADIUS - frame_width;
        let inner_width = CARD_WIDTH - frame_width * 2.0;
        let banner_height = inner_width * 6.0 / 16.0;

        // ---- banner ----
        let value = person.banner_url.as_deref();
        let banner_picture = value
            .filter(|url| url.starts_with("http"))
            .and_then(|url| self.images.get_cover_playing(url, inner_width as u32, banner_height.round() as u32, true, cx));
        let fallback = gpui::linear_gradient(
            135.0,
            gpui::linear_color_stop(alpha(tw::lime_400(), 0.15), 0.0),
            gpui::linear_color_stop(Theme::surface_base(), 1.0),
        );
        let banner = crate::user_settings_profile::banner_surface(value, px(inner_radius), fallback)
            .relative()
            .w_full()
            .h(px(banner_height))
            .flex_none()
            .overflow_hidden()
            .children(banner_picture.map(|picture| {
                crate::media::picture(picture,format!("user-popover-banner-{}",person.user_id)).absolute().inset_0().size_full().object_fit(ObjectFit::Fill).rounded_t(px(inner_radius))
            }));

        // ---- avatar with the presence ring (size-17 ring-4) ----
        let ring_color = match presence {
            1 => tw::green_500(),
            2 => tw::yellow_500(),
            3 => tw::red_500(),
            _ => alpha(palette.raised, 0.95),
        };
        let effects = crate::profile_effects::visible(if friend.is_blocked || person.is_bot == Some(true) { 0 } else { user_id });
        let decorated = effects.0[1].is_some();
        let face_size = if themed || decorated { 68. } else { 60. };
        let face = self.avatar_animated(person.avatar_url.as_deref(), &name, face_size, 16.0, cx);
        let avatar = div()
            .absolute()
            .left(px(if decorated { 20. } else { 16. }))
            .top(px(-40.0))
            .when(!decorated, |avatar| {
                avatar.child(div().absolute().left(px(-4.)).top(px(-4.)).size(px(76.)).rounded_full().bg(ring_color))
            })
            .child(
                div()
                    .id("user-popover-avatar")
                    .size(px(68.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(if themed { palette.raised } else { Theme::border_subtle() })
                    .cursor_pointer()
                    .child(
                        div()
                            .size(px(face_size))
                            .rounded_full()
                            .bg(if person.avatar_url.is_some() { palette.raised } else { tw::slate_600() })
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(face),
                    )
                    .relative().children(crate::profile_effects::frame(effects, 68.0, true))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_user_popover(cx);
                        this.open_profile_modal_for(user_id, is_bot, is_self, cx);
                    })),
            )
            .child(
                div()
                    .absolute()
                    .left(px(48.0))
                    .top(px(if mobile { 46.0 } else { 50.0 }))
                    .size(px(if mobile { 26.0 } else { 22.0 }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(!mobile && matches!(presence, 1..=3), |d| d.rounded_full().bg(palette.raised))
                    .child(centered_presence_badge(presence, mobile, if mobile { 20. } else { 16. }, 1.0, palette.raised)),
            );

        // ---- name + handle + the friend buttons ----
        let buttons = (!(is_bot && friend.is_blocked))
            .then(|| self.pm_action_buttons(&person, &palette.at(0.35), &friend, true, cx));
        let ink_palette = palette.at(0.3);
        let show_badges = !is_bot && (badges_loading || !badges.is_empty());
        let booster = guild.as_deref().and_then(|guild| {
            let detail = self.stores.profiles.users.get(&user_id).and_then(|p| p.member_details.get(guild));
            let boosting = detail.and_then(|d| d["is_booster"].as_bool())
                .unwrap_or_else(|| self.visible_member(guild, user_id).is_some_and(|m| m.booster));
            if !boosting { return None; }
            let title = crate::i18n::tr("userDetailsPopover.serverBooster");
            let since = detail.and_then(|d| d["boosted_since"].as_str())
                .and_then(Self::profile_account_date)
                .map(|date| crate::i18n::format("userDetailsPopover.boosterSince", &[("date", &date)]))
                .unwrap_or_default();
            let glyph = "icons/solar-gas-station-bold-duotone.svg";
            let label = crate::ui::user_badges::icon_label(
                glyph, Theme::accent_primary(), SharedString::from(title), SharedString::from(since),
            );
            Some(div().id("popover-booster").size(px(16.)).flex_none()
                .child(icon(glyph, 16., ink_palette.ink))
                .rich_tooltip("popover-booster-tip", title, crate::ui::Side::Top, label))
        });
        // React puts the name row `mt-3` below the avatar row; without it the avatar and the
        // display name touch (the 28px spacer row already ends at the avatar's bottom edge).
        let name_block = div()
            .debug_selector(|| "user-popover-name-row".into())
            .px(px(16.0))
            .pt(px(12.0))
            .pb(px(if show_badges { 4.0 } else { 12.0 }))
            .flex()
            .items_start()
            .gap(px(8.0))
            .child(
                div()
                    .debug_selector(|| "user-popover-identity".into())
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(24.0))
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(16.0))
                                    .line_height(px(24.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(ink_palette.ink)
                                    .child(name_label),
                            )
                            .when(is_bot && !friend.is_blocked && self.stores.profiles.verified_bot(user_id), |row| {
                                row.child(crate::ui::user_badges::verified_bot_mark("popover", 14.0))
                            })
                            .when(is_server_owner, |row| {
                                row.child(
                                    div()
                                        .id("popover-server-owner")
                                        .flex_none()
                                        .child(icon("icons/solar-crown-bold-duotone.svg", 16.0, tw::yellow_400()))
                                        .simple_tooltip_at("popover-server-owner-tip", [SharedString::from(crate::i18n::tr("userDetailsPopover.serverOwner"))], crate::ui::Side::Top),
                                )
                            })
                            .children(booster)
                            .when(is_bot, |row| {
                                row.child(
                                    div()
                                        .flex()
                                        .flex_none()
                                        .items_center()
                                        .gap(px(4.0))
                                        .px(px(4.0))
                                        .h(px(18.0))
                                        .rounded(px(6.0))
                                        .bg(alpha(tw::emerald_500(), 0.15))
                                        .child(icon("icons/solar-global-bold-duotone.svg", 14.0, tw::emerald_400()))
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(tw::emerald_400())
                                                .child(SharedString::from(crate::i18n::tr("userDetailsPopover.app"))),
                                        ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .h(px(16.0))
                            .truncate()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(ink_palette.soft)
                            .child(SharedString::from(format!("@{}", person.username))),
                    )
                    .children(crate::profile_theme::pronouns(person.pronouns.as_deref(), ink_palette.ink)),
            )
            .children(buttons);

        // ---- badges ----
        let badge_row = show_badges.then(|| {
            div().px(px(16.0)).pt(px(4.0)).pb(px(6.0)).child(
                crate::ui::UserBadges::new("user-details-popover", user_id, badges.clone(), badges_loading)
                    .skeleton_color(alpha(palette.inset, 0.5))
            )
        });

        // ---- mutual friends (-space-x-2 avatars + the count) ----
        let mutual_row = (friend.is_friend && !is_self && !is_bot && (mutual_loading || !mutual.is_empty())).then(|| {
            let mut stack = div().relative().h(px(24.0)).w(px((mutual.len().min(3).max(1) as f32 - 1.0) * 16.0 + 24.0));
            let shown = if mutual_loading { 3 } else { mutual.len().min(3) };
            for index in 0..shown {
                let friend = mutual.get(index);
                let picture = friend
                    .and_then(|friend| friend.avatar_url.as_deref())
                    .filter(|url| !url.is_empty())
                    .and_then(|url| self.images.get(url, 20, cx));
                let mut cell = div()
                    .id(SharedString::from(format!("popover-mutual-{index}")))
                    .absolute()
                    .left(px(index as f32 * 16.0))
                    .size(px(24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(palette.raised);
                // The web wraps each mutual avatar in a `SimpleTooltip` showing `@username`.
                let label = friend.map(MutualFriendItem::tooltip_label).unwrap_or_default();
                if !label.is_empty() {
                    let key = friend.map(|friend| friend.friend_id).unwrap_or_default();
                    cell = cell.simple_tooltip_at(SharedString::from(format!("popover-mutual-tip-{key}")), [label], crate::ui::Side::Bottom);
                }
                stack = stack.child(cell.child(match picture {
                    Some(picture) => img(picture).size(px(20.0)).object_fit(ObjectFit::Cover).rounded_full().into_any_element(),
                    None => div().size(px(20.0)).rounded_full().bg(alpha(palette.inset, 0.5)).into_any_element(),
                }));
            }
            div()
                .px(px(16.0))
                .pt(px(8.0))
                .pb(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(stack)
                .children((!mutual_loading).then(|| {
                    div()
                        .text_size(px(11.0))
                        .text_color(palette.tertiary())
                        .child(SharedString::from(crate::i18n::format(
                            "userDetailsPopover.mutualFriends",
                            &[("count", &mutual.len().to_string())],
                        )))
                }))
        });

        // ---- roles: dot + name chips, remove (x) and add (+) with MANAGE_ROLES ----
        let roles_row = (guild.is_some() && (!member_roles.is_empty() || can_manage_roles)).then(|| {
            let guild = guild.clone().unwrap_or_default();
            let mut chips = div().flex().flex_wrap().items_center().gap(px(6.0));
            for (role_id, role_name, color) in &member_roles {
                chips = chips.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .pl(px(8.0))
                        .pr(px(if can_manage_roles && !role_id.is_empty() { 4.0 } else { 8.0 }))
                        .h(px(ROLE_CHIP))
                        .rounded(px(8.0))
                        .bg(alpha(palette.inset, 0.4))
                        .border_1()
                        .border_color(palette.line_soft)
                        .text_size(px(12.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .child(div().size(px(8.0)).mr(px(4.0)).rounded_full().flex_none().when_some(*color, |dot, color| dot.bg(color)))
                        .child(div().max_w(px(98.0)).truncate().text_color(palette.secondary()).child(SharedString::from(role_name.clone())))
                        .when(can_manage_roles && !role_id.is_empty(), |chip| {
                            let key = (user_id, guild.clone(), role_id.clone());
                            let id = SharedString::from(format!("popover-role-remove-{role_id}"));
                            let button = div().id(id.clone()).ml(px(2.0)).size(px(16.0)).flex_none()
                                .flex().items_center().justify_center().rounded(px(5.0));
                            if self.stores.profiles.pending_role_changes.contains(&key) {
                                return chip.child(button.child(crate::ui::spinner(
                                    format!("popover-role-spinner-{role_id}"), 12.0, tw::red_400(),
                                )));
                            }
                            chip.child(button.group(id.clone()).cursor_pointer()
                                .hover(|style| style.bg(alpha(tw::red_500(), 0.2)))
                                .child(icon("icons/lucide-x.svg", 12.0, palette.muted())
                                    .group_hover(id, |style| style.text_color(tw::red_400())))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.popover_toggle_role(key.1.clone(), user_id, key.2.clone(), false, cx);
                                })))
                        }),
                );
            }
            if can_manage_roles {
                let add_guild = guild.clone();
                chips = chips.child(
                    div()
                        .id("popover-role-add")
                        .relative()
                        .size(px(ROLE_CHIP))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .bg(alpha(palette.inset, 0.4))
                        .border_1()
                        .border_color(palette.line_soft)
                        .cursor_pointer()
                        .hover(|style| style.bg(Theme::interactive_muted()).border_color(palette.line))
                        .child(crate::ui::anchor::surface_probe("popover-role-add"))
                        .child(icon("icons/lucide-plus.svg", 14.0, palette.tertiary()))
                        .on_click(cx.listener(move |this, _, window, cx| this.popover_role_menu(add_guild.clone(), user_id, window, cx))),
                );
            }
            div().px(px(16.0)).mt(px(if member_roles.is_empty() { 8.0 } else { 12.0 })).child(chips)
        });

        // ---- footer: server join date, account creation date (hidden when neither is known) ----
        let offline = matches!(status.as_deref(), None | Some("offline"));
        let allowed = !is_bot && self.profile_card_allowed(&person);
        let trophies = allowed.then(|| self.member_trophies(guild.as_deref(), user_id, "popover", &palette.at(0.55)))
            .flatten().map(|row| div().mt(px(12.)).px(px(16.)).child(row));
        let has_trophies = trophies.is_some();
        let (last_seen, card_date) = if allowed {
            self.popover_card_details(user_id, !is_self && friend.is_friend, offline, guild.is_none(), cx)
        } else {
            (None, None)
        };
        let guild_joined = guild_joined.filter(|value| Self::profile_account_date(value).is_some());
        let account_created = account_created.as_deref().and_then(Self::profile_account_date);
        let dates_row = (guild.is_some() && !friend.is_blocked && (guild_joined.is_some() || account_created.is_some())).then(|| {
            let format_date = |value: &str| {
                chrono::DateTime::parse_from_rfc3339(value)
                    .map(|date| {
                        let date = date.with_timezone(&chrono::Local);
                        use chrono::Datelike;
                        crate::dates::label(crate::dates::Ymd { y: date.year(), m: date.month(), d: date.day() }, crate::dates::DateStyle::Long)
                    })
                    .unwrap_or_else(|_| value.to_owned())
            };
            let server = guild.as_ref().and_then(|id| self.data().and_then(|data| data.guilds.iter().find(|row| &row.id == id)))
                .map(|row| (row.name.clone(), row.avatar_url.clone()));
            let mut row = div().flex().flex_wrap().items_center().gap(px(8.0)).text_size(px(11.0)).text_color(palette.secondary());
            if let Some(joined) = &guild_joined {
                let mark = match server.as_ref().and_then(|(_, url)| url.as_deref()).and_then(|url| self.images.get(url, 16, cx)) {
                    Some(picture) => img(picture).size(px(16.0)).flex_none().object_fit(ObjectFit::Cover).rounded_full().into_any_element(),
                    None => icon("icons/lucide-square-arrow-out-up-right.svg", 16.0, palette.tertiary()).into_any_element(),
                };
                let tip = server.as_ref().map(|(name, _)| name.clone()).unwrap_or_else(|| crate::i18n::tr("userDetailsPopover.serverJoin").to_owned());
                row = row.child(div().flex().items_center().gap(px(4.0))
                    .child(div().id("popover-guild-joined").flex_none().child(mark)
                        .simple_tooltip_at("popover-guild-joined", [SharedString::from(tip)], crate::ui::Side::Top))
                    .child(SharedString::from(format_date(joined))));
            }
            if guild_joined.is_some() && account_created.is_some() {
                row = row.child(div().text_color(palette.muted()).child("•"));
            }
            if let Some(created) = &account_created {
                row = row.child(div().flex().items_center().gap(px(4.0))
                    .child(div().id("popover-account-created").flex_none()
                        .child(img("icons/jubbio-logo.svg").size(px(16.0)).object_fit(ObjectFit::Contain))
                        .simple_tooltip_at("popover-account-created", [SharedString::from(crate::i18n::tr("userDetailsPopover.accountCreation").to_owned())], crate::ui::Side::Top))
                    .child(SharedString::from(created.clone())));
            }
            div().px(px(16.0)).pb(px(12.0)).mt(px(12.0)).pt(px(12.0)).border_t_1().border_color(palette.line_soft).child(row)
        }).or_else(|| card_date.map(|date| {
            div().mx(px(16.)).mt(px(12.)).pt(px(12.)).pb(px(12.))
                .border_t_1().border_color(palette.line_soft)
                .flex().flex_wrap().items_center().justify_between().gap_x(px(12.)).gap_y(px(4.))
                .text_size(px(12.)).line_height(px(16.)).font(crate::theme::inter(FontWeight::MEDIUM))
                .child(div().flex().items_center().gap(px(8.)).text_color(palette.tertiary())
                    .child(img("icons/jubbio-logo.svg").size(px(16.)).flex_none().object_fit(ObjectFit::Contain))
                    .child(crate::i18n::tr("profileModal.accountCreation")))
                .child(div().id("popover-account-created").debug_selector(|| "popover-account-created".into())
                    .text_color(palette.secondary()).font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM))).child(date))
        }));

        // ---- bio ----
        let bio = person.bio.as_deref().filter(|b| !b.trim().is_empty()).map(|bio| {
            // the backend sends the bio HTML-escaped (`&#x2F;` for `/`); the web's BioRenderer decodes it first
            let bio = crate::server_settings::decode_entities(bio);
            let bio = bio.as_str();
            let bio_palette = palette.at(0.6);
            let long = bio.lines().count() > 3 || bio.chars().count() > 150;
            let shown_max = if bio_expanded { 176.0 } else { 60.0 };
            let body = crate::chat::text::pre_line(self, cx, "user-popover-bio", bio, crate::chat::text::Style { size: 12.0, color: bio_palette.soft_body(), link_color: Some(bio_palette.link), link_hover: Some(bio_palette.link_hover), ..crate::chat::text::Style::bio() }, 19.5);
            div()
                .px(px(16.0))
                .py(px(12.0))
                .flex()
                .flex_col()
                .child(div().max_h(px(shown_max)).overflow_hidden().child(body))
                .when(long, |col| {
                    col.child(
                        div()
                            .id("user-popover-bio-toggle")
                            .mt(px(4.0))
                            .text_size(px(11.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(alpha(bio_palette.ink, 0.8))
                            .hover(|s| s.text_color(bio_palette.ink))
                            .cursor_pointer()
                            // No press feedback: this is a plain text toggle, it must not scale down.
                            .press_scale(false)
                            .child(SharedString::from(crate::i18n::tr(if bio_expanded {
                                "userDetailsPopover.showLess"
                            } else {
                                "userDetailsPopover.showMore"
                            })))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(state) = this.user_popover.as_mut() {
                                    state.bio_expanded = !state.bio_expanded;
                                }
                                cx.notify();
                            })),
                    )
                })
        });

        // ---- ActivityCard: px-4 py-3 ----
        let voice_app = guild.as_deref().filter(|_| allowed)
            .and_then(|id| self.voice_profile_app(id, &user_id.to_string(), cx))
            .map(|row| div().px(px(16.)).py(px(8.)).child(row));
        let activity_row = self.activity_of(user_id).filter(|_| allowed).map(|activity| div().px(px(16.0)).py(px(12.0)).child(self.activity_card("user-popover", &activity, cx)));

        // ---- quick message (border-t px-4 pb-4 pt-3) ----
        let has_text = !message.read(cx).text().trim().is_empty();
        let quick = (!is_self && !is_bot && (friend.is_friend || person.allow_direct_messages.as_deref() != Some("none"))).then(|| {
            div()
                .px(px(16.0))
                .pt(px(12.0))
                .pb(px(16.0))
                .border_t_1()
                .border_color(palette.line_soft)
                .child(
                    div()
                        .h(px(34.0))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(palette.line_soft)
                        .in_focus(|s| s.border_color(palette.line))
                        .bg(if themed { palette.inset } else { alpha(Theme::surface_inset(), 0.4) })
                        .child(div().flex_1().min_w_0().text_size(px(12.0)).child(message.clone()))
                        .when(has_text, |row| {
                            row.child(
                                div()
                                    .id("user-popover-send")
                                    .size(px(24.0))
                                    .flex()
                                    .flex_none()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(Theme::accent_primary())
                                    .border_1()
                                    .border_color(alpha(Theme::on_accent_button(), 0.22))
                                    .when(Theme::is_dark(), |button| button.border_raised())
                                    .opacity(if sending { 0.5 } else { 1.0 })
                                    .cursor_pointer()
                                    .child(icon("icons/lucide-send.svg", 12.0, tw::black()))
                                    .on_click(cx.listener(|this, _, _, cx| this.send_popover_message(cx))),
                            )
                        }),
                )
        });

        use crate::user_settings_profile_preview::StatusSurface;
        let bubble = if is_self {
            let editor = self.user_popover.as_ref().and_then(|state| state.status_editor.clone());
            Some(self.profile_status_bubble(
                StatusSurface::Popover, person.custom_status.as_ref(), editor, palette.status_background(), palette.themed, cx,
            ))
        } else {
            self.profile_header_status(&person, offline || status.as_deref() == Some("invisible"), last_seen, &palette, cx)
        };
        let status = bubble.map(|bubble| {
            div().ml(px(if decorated { 112. } else { 100. })).mr(px(16.0)).mt(px(-12.0)).child(bubble)
        });
        let column = div()
            .flex()
            .flex_col()
            .child(banner)
            .child(div().relative().min_h(px(if decorated { 32. } else { 28. })).flex_none().child(avatar).children(status))
            .child(name_block)
            .children(self.bot_profile_panel(&person, guild.clone(), "popover", &palette.at(0.5), cx))
            .children(badge_row)
            .children(mutual_row)
            .children(roles_row)
            .children(trophies)
            .children(bio)
            .children(voice_app)
            .children(activity_row)
            .children(dates_row)
            .children(quick)
            .relative()
            .children(crate::profile_effects::opening(
                effects, user_id, "popover", 0,
                gpui::Corners::all(px(inner_radius)),
            ));

        // ---- placement: side right, align start, offset 8 / 4, collision padding 16 ----
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let (ax, ay, aw) = (f32::from(anchor.origin.x), f32::from(anchor.origin.y), f32::from(anchor.size.width));
        let flip = ax + aw + 8.0 + CARD_WIDTH > vw - 16.0;
        let x = if flip { ax - 8.0 - CARD_WIDTH } else { ax + aw + 8.0 };
        let x = x.clamp(16.0, (vw - CARD_WIDTH - 16.0).max(16.0));
        let max_height = (vh - 32.0).max(120.0);
        let y = ay + 4.0;

        let card = div()
            .id("user-popover-card")
            .debug_selector(|| "user-popover-card".into())
            .relative()
            .w(px(CARD_WIDTH))
            .max_h(px(max_height))
            .p(px(frame_width))
            .rounded(px(CARD_RADIUS))
            .bg(palette.raised)
            .shadow(vec![gpui::BoxShadow {
                color: alpha(tw::black(), 0.4).into(),
                offset: point(px(0.0), px(16.0)),
                blur_radius: px(40.0),
                spread_radius: px(0.0),
            }])
            .when(themed, |c| {
                c.bg(gpui::linear_gradient(
                    180.0,
                    gpui::linear_color_stop(palette.top, 0.0),
                    gpui::linear_color_stop(palette.bottom, 1.0),
                ))
            })
            .child(
                div()
                    .w_full()
                    .overflow_hidden()
                    .rounded(px(inner_radius))
                    .bg(palette.raised)
                    .child(
                        div()
                            .id("user-popover-content")
                            .w_full()
                            .when(has_trophies, |d| d.max_h(px(max_height - 2.0 * frame_width)).overflow_y_scroll())
                            .rounded(px(inner_radius))
                            .when(themed, |c| {
                                c.bg(gpui::linear_gradient(
                                    180.0,
                                    gpui::linear_color_stop(palette.top, 0.0),
                                    gpui::linear_color_stop(palette.bottom, 1.0),
                                ))
                            })
                            .child(column),
                    ),
            )
            .child(crate::ui::raised_edge(CARD_RADIUS));

        let view = cx.entity();
        let top = y.clamp(16.0, (vh - 200.0).max(16.0));
        Some(
            crate::ui::popover(point(px(x), px(top)))
                .bare()
                .on_dismiss(move |window, cx| {
                    if !anchor.contains(&window.mouse_position()) {
                        view.update(cx, |this, cx| {
                            // the open "add role" list is a layer of its own: using it is not leaving the card
                            if this.open_menu.as_ref().is_some_and(|open| matches!(open.owner, crate::menus::Owner::PopoverRoles(..))) {
                                return;
                            }
                            if this.user_popover.as_ref().is_some_and(|state| state.status_editor.is_some()) {
                                return;
                            }
                            this.close_user_popover(cx)
                        });
                    }
                })
                .child(card)
                .into_any_element(),
        )
    }
}

/// A role colour: React gets it as a number or as `#rrggbb`; 0 / empty means none.
/// Height of a role chip, and the side of the square add (+) button next to them.
const ROLE_CHIP: f32 = 28.0;

fn role_ink(value: &serde_json::Value) -> Option<gpui::Rgba> {
    let number = match value {
        serde_json::Value::Number(number) => number.as_u64().map(|n| n as u32),
        serde_json::Value::String(text) => match text.strip_prefix('#') {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => text.parse::<u32>().ok(),
        },
        _ => None,
    };
    number.filter(|color| *color != 0).map(gpui::rgb)
}

impl HomeView {
    /// The member's role IDs in the open server.
    fn popover_member_role_ids(&self, guild: &str, user: i64) -> Vec<String> {
        self.stores.profiles.users.get(&user)
            .and_then(|profile| profile.member_details.get(guild))
            .and_then(|detail| detail["roles"].as_array())
            .map(|rows| rows.iter().filter_map(member_role_id).collect())
            .unwrap_or_default()
    }

    /// React `handleToggleRole` / `handleRemoveRole`: assign or remove the role, then update the card at once.
    pub(crate) fn popover_toggle_role(&mut self, guild: String, user: i64, role_id: String, assign: bool, cx: &mut Context<Self>) {
        let key = (user, guild.clone(), role_id.clone());
        if self.data().is_none() || !self.stores.profiles.pending_role_changes.insert(key.clone()) {
            return;
        }
        cx.notify();
        self.run_in_background(
            move |api| {
                if assign {
                    crate::rest::guilds::assign_role_to_members(&api, &guild, &role_id, &[user]).map(|_| ())
                } else {
                    crate::rest::guilds::remove_role_from_members(&api, &guild, &role_id, &[user]).map(|_| ())
                }
            },
            move |this, result, cx| {
                this.stores.profiles.pending_role_changes.remove(&key);
                cx.notify();
                if result.is_err() {
                    return;
                }
                let (user, guild, role_id) = key;
                let mut roles = this.stores.profiles.users.get(&user)
                    .and_then(|profile| profile.member_details.get(&guild))
                    .and_then(|detail| detail["roles"].as_array()).cloned().unwrap_or_default();
                if assign {
                    if !roles.iter().any(|row| member_role_id(row).as_ref() == Some(&role_id)) {
                        roles.push(serde_json::Value::String(role_id));
                    }
                } else {
                    roles.retain(|row| member_role_id(row).as_ref() != Some(&role_id));
                }
                this.refresh_member_roles(user, &guild, Some(&roles), cx);
            },
            cx,
        );
    }

    /// The "add role" list (React `PopoverContent`): every server role with a check for the ones the member has.
    pub(crate) fn popover_role_menu(&mut self, guild: String, user: i64, window: &mut gpui::Window, cx: &mut Context<Self>) {
        use crate::ui::MenuEntry;
        let has = self.popover_member_role_ids(&guild, user);
        let mut roles: Vec<(i64, String, String)> = self.guild_role_rows(&guild).into_iter()
            .filter_map(|(id, role)| {
                let name = role["name"].as_str()?;
                (name != "all" && name != "@everyone").then(|| (role["position"].as_i64().unwrap_or(0), name.to_owned(), id))
            })
            .collect();
        roles.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut entries: Vec<MenuEntry> = roles.into_iter()
            .map(|(_, name, id)| MenuEntry::item(format!("role:{id}"), name).checked(has.contains(&id)))
            .collect();
        if entries.is_empty() {
            entries.push(MenuEntry::item("", crate::i18n::tr("userDetailsPopover.noRolesFound")).disabled(true));
        }
        let at = crate::ui::anchor::bounds("popover-role-add")
            .map(|bounds| point(bounds.right() + px(8.0), bounds.top()))
            .unwrap_or(window.mouse_position());
        self.show_menu(crate::menus::Owner::PopoverRoles(guild, user), entries, Vec::new(), at, window, cx);
    }

    pub(crate) fn popover_roles_picked(&mut self, guild: String, user: i64, action: &str, cx: &mut Context<Self>) {
        let Some(role_id) = action.strip_prefix("role:") else { return };
        let assign = !self.popover_member_role_ids(&guild, user).iter().any(|id| id == role_id);
        self.popover_toggle_role(guild, user, role_id.to_owned(), assign, cx);
    }
}
