//! Ownership (danger zone) tab, OwnershipSettings.tsx: the current owner, the transfer preview, the member picker
//! and the transfer button. The password / Google / 2FA confirmation is shared with "delete server"
//! (`server_settings::sensitive`).
use crate::home::HomeView;
use crate::input::{Edited, Submit, TextInput};
use crate::rest::guilds::GuildMemberListItem;
use crate::server_settings::sensitive::Purpose;
use crate::theme::{alpha, tw, Theme};
use crate::ui::{icon, Dialog};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, SharedString};

/// A chosen transfer target.
#[derive(Clone)]
pub struct TargetMember {
    pub user_id: i64,
    pub name: String,
    pub avatar_url: Option<String>,
}

pub struct OwnershipState {
    pub loaded: bool,
    pub members: Vec<GuildMemberListItem>,
    pub picker_open: bool,
    pub selected: Option<TargetMember>,
    pub search: Entity<TextInput>,
    pub query: String,
    request: u64,
    loading: bool,
    next_cursor: Option<String>,
    error: Option<String>,
    scroll: gpui::UniformListScrollHandle,
}

impl OwnershipState {
    pub(crate) fn clear_selection(&mut self) {
        self.selected = None;
    }
}

fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect::<String>().to_uppercase()
}

impl HomeView {
    pub(crate) fn bench_owner_picker(&mut self, cx: &mut Context<Self>) {
        self.ss_ownership_ensure_loaded(cx);
        let state = self.server_settings.as_mut().unwrap().ownership.as_mut().unwrap();
        state.loaded = true;
        state.members = (2..=41).map(|user_id| GuildMemberListItem {
            user_id, username: format!("test-üye-{user_id}"), ..Default::default()
        }).collect();
        self.ss_own_open_picker(cx);
    }

    pub(crate) fn ss_ownership_ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.server_settings.as_ref().and_then(|s| s.ownership.as_ref()).is_some() {
            return;
        }
        let search = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("serverSettings.members.searchPlaceholder"), false, cx)
                .with_placeholder_alpha(1.0)
                .with_text_size(14.0)
        });
        cx.subscribe(&search, |this, input, _: &Edited, cx| {
            if let Some(os) = this.server_settings.as_mut().and_then(|s| s.ownership.as_mut()) {
                if !os.query.is_empty() && os.query != input.read(cx).text().trim() {
                    os.query.clear();
                    this.ss_load_ownership_members(None, cx);
                }
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&search, |this, _, _: &Submit, cx| this.ss_ownership_search(cx)).detach();
        if let Some(ss) = self.server_settings.as_mut() {
            ss.ownership = Some(OwnershipState {
                loaded: false,
                members: Vec::new(),
                picker_open: false,
                selected: None,
                search,
                query: String::new(),
                request: 0,
                loading: false,
                next_cursor: None,
                error: None,
                scroll: Default::default(),
            });
        }
        self.ss_load_ownership_members(None, cx);
    }

    fn ss_ownership_search(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut().and_then(|s| s.ownership.as_mut()) else { return };
        let query = state.search.read(cx).text().trim();
        if query.chars().count() < 3 {
            return;
        }
        state.query = query.to_owned();
        self.ss_load_ownership_members(None, cx);
    }

    fn ss_load_ownership_members(&mut self, cursor: Option<String>, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let me_id = self.data().map(|d| d.me.id).unwrap_or(0);
        let Some(settings) = self.server_settings.as_mut() else { return };
        let guild_id = settings.guild_id.clone();
        let Some(state) = settings.ownership.as_mut() else { return };
        if cursor.is_some() && state.loading { return; }
        let request = crate::navigation::next_request_epoch();
        state.request = request;
        state.loading = true;
        state.error = None;
        let append = cursor.is_some();
        if !append {
            state.loaded = false;
            state.next_cursor = None;
        }
        let query = state.query.clone();
        let target = guild_id.clone();
        cx.notify();
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            if !query.is_empty() {
                let members = crate::rest::guilds::search_guild_members(&api, &target, &query, None)?;
                return Ok::<_, crate::app_api::ApiError>((members, None));
            }
            let opts = crate::rest::guilds::GetGuildMembersOpts {
                force: Some(true), flat: Some(true), cursor: cursor.clone(), ..Default::default()
            };
            let page = crate::rest::guilds::get_guild_members(&api, &target, Some(&opts))?;
            let next = page.page_info.filter(|info| info.has_next && !info.next_cursor.is_empty())
                .map(|info| info.next_cursor)
                .filter(|next| cursor.as_ref() != Some(next));
            Ok((page.members.unwrap_or_default(), next))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(os) = this.server_settings.as_mut().filter(|s| s.guild_id == guild_id)
                    .and_then(|s| s.ownership.as_mut()).filter(|state| state.request == request)
                else { return };
                os.loading = false;
                os.loaded = true;
                match result {
                    Ok((members, next)) => {
                        if !append { os.members.clear(); }
                        let mut seen: std::collections::HashSet<_> =
                            os.members.iter().map(|member| member.user_id).collect();
                        os.members.extend(members.into_iter().filter(|member| {
                            member.user_id != me_id && seen.insert(member.user_id)
                        }));
                        os.next_cursor = next;
                    }
                    Err(error) => {
                        if !append { os.members.clear(); }
                        os.error = Some(error.message);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn ss_own_avatar(&mut self, url: Option<&str>, name: &str, size: f32, crown: f32, cx: &mut Context<Self>) -> AnyElement {
        let picture = self.avatar(url.filter(|u| !u.is_empty()), name, size, size * 0.4, cx);
        let (badge, glyph) = (crown, crown * 0.6);
        div()
            .relative()
            .size(px(size))
            .flex_none()
            .child(picture)
            .when(crown > 0.0, |d| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(-if size > 44.0 { 4.0 } else { 2.0 }))
                        .right(px(-if size > 44.0 { 4.0 } else { 2.0 }))
                        .size(px(badge))
                        .rounded_full()
                        .bg(Theme::accent_primary())
                        .border_2()
                        .border_color(Theme::border_strong())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("icons/solar-crown-bold-duotone.svg", glyph, Theme::surface_base())),
                )
            })
            .into_any_element()
    }

    pub(crate) fn ss_ownership(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.ss_ownership_ensure_loaded(cx);
        let tr = crate::i18n::tr;
        let (owner_name, owner_avatar) = self
            .data()
            .map(|d| {
                let me = &d.me;
                (me.display_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| me.username.clone()), me.avatar_url.clone())
            })
            .unwrap_or_else(|| (tr("serverSettings.ownership.loading").to_owned(), None));
        let selected = self.server_settings.as_ref().and_then(|s| s.ownership.as_ref()).and_then(|o| o.selected.clone());
        let transferring = self.server_settings.as_ref().and_then(|s| s.sensitive.as_ref()).is_some_and(|f| f.is_busy());

        // current owner
        let current_avatar = self.ss_own_avatar(owner_avatar.as_deref(), &owner_name, 48.0, 20.0, cx);
        let current = div()
            .child(
                div().mb(px(12.0)).child(
                    crate::ui::SectionHeader::new(tr("serverSettings.ownership.currentOwner"))
                        .icon("icons/solar-crown-bold-duotone.svg")
                        .description(tr("serverSettings.ownership.currentOwnerDesc"))
                        .element(),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .p(px(16.0))
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(alpha(Theme::surface_raised(), 0.4))
                    .child(current_avatar)
                    .child(
                        div()
                            .flex_1()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(owner_name.clone())),
                            )
                            .child(
                                div().text_size(px(12.0)).text_color(Theme::text_tertiary()).child(tr("serverSettings.ownership.serverOwner")),
                            ),
                    )
                    .child(
                        div()
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(px(10.0))
                            .bg(Theme::accent_subtle())
                            .border_1()
                            .border_color(Theme::accent_border())
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::accent_primary_text())
                            .child(tr("serverSettings.ownership.ownerBadge")),
                    ),
            );

        // warning
        let dot_line = |key: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().size(px(4.0)).flex_none().rounded_full().bg(alpha(tw::amber_400(), 0.6)))
                .child(tr(key))
        };
        let warning = div()
            .mb(px(16.0))
            .p(px(16.0))
            .rounded(px(14.0))
            .bg(alpha(tw::amber_500(), 0.05))
            .border_1()
            .border_color(alpha(tw::amber_500(), 0.2))
            .flex()
            .items_start()
            .gap(px(12.0))
            .child(
                div()
                    .mt(px(2.0))
                    .size(px(20.0))
                    .flex_none()
                    .rounded_full()
                    .bg(alpha(tw::amber_500(), 0.2))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(tw::amber_500())
                    .child("!"),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .text_size(px(12.0))
                    .text_color(Theme::text_secondary())
                    .child(
                        div()
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(tw::amber_400())
                            .child(tr("serverSettings.ownership.transferWarningTitle")),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(dot_line("serverSettings.ownership.transferWarningPerms"))
                            .child(dot_line("serverSettings.ownership.transferWarningLose"))
                            .child(dot_line("serverSettings.ownership.transferWarningIrreversible")),
                    ),
            );

        // transfer preview
        let preview_owner = self.ss_own_avatar(owner_avatar.as_deref(), &owner_name, 40.0, 16.0, cx);
        let label = |key: &'static str| div().text_size(px(11.0)).text_color(Theme::text_muted()).child(tr(key));
        let name_line = |text: String, color: gpui::Rgba| {
            div()
                .truncate()
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(color)
                .child(SharedString::from(text))
        };
        let new_owner: AnyElement = match &selected {
            Some(member) => {
                let avatar = self.ss_own_avatar(member.avatar_url.as_deref(), &member.name, 40.0, 0.0, cx);
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(avatar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(name_line(member.name.clone(), Theme::text_secondary()))
                            .child(label("serverSettings.ownership.newOwnerLabel")),
                    )
                    .child(
                        div()
                            .id("ss-own-clear")
                            .size(px(24.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5)))
                            .child(icon("icons/lucide-x.svg", 16.0, Theme::text_tertiary()))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(os) = this.server_settings.as_mut().and_then(|s| s.ownership.as_mut()) {
                                    os.clear_selection();
                                    cx.notify();
                                }
                            })),
                    )
                    .into_any_element()
            }
            None => div()
                .id("ss-own-empty-slot")
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(12.0))
                .cursor_pointer()
                .group("ss-own-empty-slot")
                .on_click(cx.listener(|this, _, _, cx| this.ss_own_open_picker(cx)))
                .child(
                    div()
                        .size(px(40.0))
                        .flex_none()
                        .rounded_full()
                        .bg(Theme::surface_overlay())
                        .border_2()
                        .border_color(Theme::border_default())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(18.0))
                        .text_color(Theme::text_muted())
                        .child("?"),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(name_line(tr("serverSettings.ownership.selectMemberHint").to_owned(), Theme::text_tertiary()))
                        .child(label("serverSettings.ownership.newOwnerLabel")),
                )
                .into_any_element(),
        };
        let preview = div()
            .p(px(16.0))
            .rounded(px(14.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.4))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(12.0))
                            .child(preview_owner)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(name_line(owner_name.clone(), Theme::text_secondary()))
                                    .child(label("serverSettings.ownership.currentOwnerLabel")),
                            ),
                    )
                    .child(div().flex_none().child(icon("icons/lucide-arrow-right.svg", 20.0, Theme::text_muted())))
                    .child(new_owner),
            )
            .child(
                div()
                    .id("ss-own-pick")
                    .mt(px(16.0))
                    .w_full()
                    .py(px(10.0))
                    .px(px(16.0))
                    .flex()
                    .justify_center()
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(alpha(Theme::surface_overlay(), 0.4))
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.6)))
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(tr(if selected.is_some() {
                        "serverSettings.ownership.changeMember"
                    } else {
                        "serverSettings.ownership.selectMember"
                    }))
                    .on_click(cx.listener(|this, _, _, cx| this.ss_own_open_picker(cx))),
            );

        let transfer_button = selected.clone().map(|member| {
            let base = div()
                .id("ss-own-transfer")
                .mt(px(16.0))
                .w_full()
                .py(px(12.0))
                .px(px(16.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .rounded(px(10.0))
                .border_1()
                .border_color(alpha(tw::red_500(), 0.2))
                .bg(alpha(tw::red_500(), 0.1))
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(tw::red_400())
                .child(if transferring {
                    crate::ui::spinner("ss-own-transfer-sp", 16.0, tw::red_400()).into_any_element()
                } else {
                    icon("icons/solar-crown-bold-duotone.svg", 16.0, tw::red_400()).into_any_element()
                })
                .child(tr(if transferring { "serverSettings.ownership.transferring" } else { "serverSettings.ownership.transferButton" }));
            if transferring {
                base.opacity(0.5).cursor_not_allowed()
            } else {
                base.cursor_pointer()
                    .hover(|s| s.bg(alpha(tw::red_500(), 0.15)).border_color(alpha(tw::red_500(), 0.3)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.ss_sensitive_open(Purpose::Transfer { user: member.user_id }, cx)
                    }))
            }
        });

        let transfer = div()
            .child(
                div().mb(px(12.0)).child(
                    crate::ui::SectionHeader::new(tr("serverSettings.ownership.transferTitle"))
                        .icon("icons/solar-transfer-horizontal-bold-duotone.svg")
                        .description(tr("serverSettings.ownership.transferDesc"))
                        .element(),
                ),
            )
            .child(warning)
            .child(preview)
            .children(transfer_button);

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(current)
            .child(div().w_full().h(px(1.0)).bg(Theme::border_default()))
            .child(transfer)
            .into_any_element()
    }

    fn ss_own_open_picker(&mut self, cx: &mut Context<Self>) {
        if let Some(os) = self.server_settings.as_mut().and_then(|s| s.ownership.as_mut()) {
            os.picker_open = true;
            cx.notify();
        }
    }

    pub(crate) fn ss_ownership_close_picker(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(os) = self.server_settings.as_mut().and_then(|s| s.ownership.as_mut()).filter(|o| o.picker_open) else {
            return false;
        };
        os.picker_open = false;
        cx.notify();
        true
    }

    /// `MemberSelector` in a dialog: one pick closes it.
    pub(crate) fn ss_ownership_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let cursor_near_end = self.server_settings.as_ref()?.ownership.as_ref()
            .filter(|state| state.picker_open && !state.loading && state.error.is_none() && state.query.is_empty())
            .and_then(|state| {
                let metrics = crate::ui::ScrollMetrics::from_uniform(&state.scroll);
                let near_end = metrics.scrolled > 0.0
                    && metrics.scrolled + 400.0 + 50.0 * 66.0 > metrics.content;
                state.next_cursor.clone().filter(|_| near_end)
            });
        if let Some(cursor) = cursor_near_end {
            self.ss_load_ownership_members(Some(cursor), cx);
        }
        let os = self.server_settings.as_ref()?.ownership.as_ref().filter(|o| o.picker_open)?;
        let tr = crate::i18n::tr;
        let search = os.search.clone();
        let can_search = search.read(cx).text().trim().chars().count() >= 3;
        let scroll = os.scroll.clone();
        let loaded = os.loaded;
        let members = os.members.clone();
        let next = os.next_cursor.clone();
        let loading = os.loading;
        let error = os.error.clone();
        let count = members.len();
        let body: AnyElement = if !loaded {
            div()
                .h(px(400.0))
                .flex()
                .items_center()
                .justify_center()
                .child(crate::ui::spinner("ss-own-members-loading", 24.0, Theme::text_tertiary()))
                .into_any_element()
        } else if members.is_empty() {
            div()
                .h(px(400.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(80.0))
                        .rounded_full()
                        .bg(alpha(Theme::surface_overlay(), 0.3))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon("icons/solar-users-group-rounded-bold-duotone.svg", 40.0, Theme::text_muted())),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(Theme::text_tertiary())
                        .child(crate::i18n::tr("serverSettings.memberSelector.noMembers")),
                )
                .into_any_element()
        } else {
            let list = gpui::uniform_list(
                "ss-own-members",
                count,
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    range
                        .map(|index| {
                            let member = &members[index];
                            let name = member
                                .display_name
                                .clone()
                                .filter(|n| !n.is_empty())
                                .unwrap_or_else(|| member.username.clone());
                            let picture = this.avatar(member.avatar_url.as_deref().filter(|u| !u.is_empty()), &name, 28.0, 12.0, cx);
                            let (uid, avatar, pick_name) = (member.user_id, member.avatar_url.clone(), name.clone());
                            div().h(px(66.0)).pb(px(8.0)).child(
                                div()
                                    .id(SharedString::from(format!("ss-own-m-{uid}")))
                                    .h(px(58.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .p(px(12.0))
                                    .rounded(px(10.0))
                                    .border_1()
                                    .border_color(Theme::border_default())
                                    .bg(alpha(Theme::surface_overlay(), 0.3))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(Theme::interactive_hover()))
                                    .child(picture)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .child(
                                                        div()
                                                            .truncate()
                                                            .text_size(px(12.0))
                                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                                            .text_color(Theme::text_secondary())
                                                            .child(SharedString::from(name)),
                                                    )
                                                    .when(member.is_owner == Some(true), |row| {
                                                        row.child(icon("icons/solar-crown-bold-duotone.svg", 14.0, tw::amber_400()))
                                                    }),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(Theme::text_tertiary())
                                                    .child(SharedString::from(format!("@{}", member.username))),
                                            ),
                                    )
                                    .child(div().size(px(16.0)).flex_none().rounded(px(4.0)).border_2().border_color(Theme::border_default()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(os) = this.server_settings.as_mut().and_then(|s| s.ownership.as_mut()) {
                                            os.selected = Some(TargetMember {
                                                user_id: uid,
                                                name: pick_name.clone(),
                                                avatar_url: avatar.clone(),
                                            });
                                            os.picker_open = false;
                                            cx.notify();
                                        }
                                    })),
                            )
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(scroll.clone())
            .size_full();
            div()
                .relative()
                .h(px(400.0))
                .child(list)
                .child(crate::ui::scrollbar(
                    "ss-own-members-scrollbar",
                    crate::ui::ScrollMetrics::from_uniform(&scroll),
                    crate::ui::ScrollTarget::Uniform(scroll.clone()),
                ))
                .into_any_element()
        };
        let close = cx.entity();
        Some(
            Dialog::new("ss-own-picker")
                .max_width(512.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.ss_ownership_close_picker(cx);
                    })
                })
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(16.0))
                        .border_b_1()
                        .border_color(Theme::border_subtle())
                        .child(
                            div()
                                .text_size(px(18.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(tr("serverSettings.ownership.selectNewOwner")),
                        )
                        .child(
                            div()
                                .mt(px(4.0))
                                .text_size(px(14.0))
                                .text_color(Theme::text_tertiary())
                                .child(tr("serverSettings.ownership.selectNewOwnerDesc")),
                        ),
                )
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .h(px(40.0))
                                .px(px(12.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .rounded(px(14.0))
                                .border_1()
                                .border_color(Theme::border_default())
                                .bg(alpha(Theme::surface_overlay(), 0.4))
                                .child(icon("icons/solar-magnifer-bold-duotone.svg", 16.0, Theme::text_tertiary()))
                                .child(div().flex_1().min_w_0().child(search))
                                .when(can_search, |row| row.child(
                                    crate::ui::dialog::DialogButton::new(
                                        "ss-own-search", crate::i18n::tr("common.search"),
                                    ).on_click(cx.listener(|this, _, _, cx| this.ss_ownership_search(cx))),
                                )),
                        )
                        .child(body)
                        .children(error.map(|error| {
                            div().text_size(px(12.0)).text_color(Theme::danger()).child(error)
                        }))
                        .children((!loading && (next.is_some() || os.error.is_some())).then(|| {
                            let label = if os.error.is_some() {
                                tr("common.retry").to_owned()
                            } else {
                                crate::i18n::tr("search.loadMore").to_owned()
                            };
                            crate::ui::dialog::DialogButton::new("ss-own-load-more", label)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.ss_load_ownership_members(next.clone(), cx);
                                }))
                        })),
                )
                .child(
                    div().px(px(16.0)).py(px(12.0)).border_t_1().border_color(Theme::border_subtle()).child(
                        div()
                            .id("ss-own-picker-cancel")
                            .w_full()
                            .h(px(40.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(14.0))
                            .bg(alpha(Theme::surface_inset(), 0.4))
                            .border_1()
                            .border_color(Theme::border_subtle())
                            .cursor_pointer()
                            .hover(|s| s.bg(Theme::interactive_muted()))
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(tr("serverSettings.ownership.cancelButton"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.ss_ownership_close_picker(cx);
                            })),
                    ),
                )
                .into_any_element(),
        )
    }
}

#[allow(dead_code)]
fn _unused(name: &str) -> String {
    initials(name)
}
