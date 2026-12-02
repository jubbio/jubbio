//! Server bans: React BannedMembersManagement, including the shared ban/unban controls.
use super::*;
use crate::input::Submit;
use crate::rest::guilds::{BanPayload, BannedMember, BannedMemberUser};
use crate::ui::{Button, ButtonSize, ButtonVariant, Field, SimpleTooltip};

pub struct BansState {
    rows: Vec<BannedMember>,
    loading: bool,
    error: Option<String>,
    request: u64,
    search: Entity<TextInput>,
    search_open: bool,
    page: usize,
    ban_input: Entity<TextInput>,
    reason: Entity<TextInput>,
    ban_at: Option<gpui::Point<gpui::Pixels>>,
    seconds: i64,
    banning: bool,
    unban: Option<BannedMember>,
    unbanning: bool,
}

impl BansState {
    pub(crate) fn bench_open_ban(&mut self) {
        self.ban_at = Some(gpui::point(px(460.0), px(120.0)));
    }
}

fn user_name(user: Option<&BannedMemberUser>, id: i64) -> String {
    user.and_then(|u| u.display_name.as_ref().filter(|s| !s.is_empty()).or(Some(&u.username)))
        .cloned()
        .unwrap_or_else(|| crate::i18n::format("serverSettings.bans.userLabel", &[("id", &id.to_string())]))
}

fn ban_payload(input: &str, reason: &str, seconds: i64) -> Option<BanPayload> {
    let input = input.trim();
    if input.is_empty() || ![0, 3600, 86400, 604800, -1].contains(&seconds) {
        return None;
    }
    let numeric = input.bytes().all(|b| b.is_ascii_digit());
    let mut payload = BanPayload {
        reason: (!reason.trim().is_empty()).then(|| reason.trim().to_owned()),
        delete_message_seconds: Some(seconds),
        ..Default::default()
    };
    if numeric {
        payload.user_id = Some(input.parse::<i64>().ok().filter(|id| *id > 0)?);
    } else {
        payload.username = Some(input.to_owned());
    }
    Some(payload)
}

impl HomeView {
    pub(super) fn ss_bans_fixture(&mut self, cx: &mut Context<Self>) {
        self.ss_bans_ensure(cx);
        let bs = self.server_settings.as_mut().unwrap().bans.as_mut().unwrap();
        bs.request = crate::navigation::next_request_epoch();
        bs.loading = false;
        bs.rows = (0..3)
            .map(|index| BannedMember {
                id: index.to_string(),
                guild_id: "qa-guild".into(),
                user_id: 100 + index,
                user: Some(BannedMemberUser {
                    user_id: 100 + index,
                    username: format!("kullanici{index}"),
                    display_name: Some(format!("Örnek Üye {}", index + 1)),
                }),
                banned_reason: Some(
                    [
                        "Topluluk kurallarına aykırı paylaşım",
                        "İstenmeyen mesajlar",
                        "Tekrarlanan ihlal",
                    ][index as usize]
                        .into(),
                ),
                banned_by_user: Some(BannedMemberUser {
                    username: "moderator".into(),
                    display_name: Some("Moderatör".into()),
                    ..Default::default()
                }),
                banned_at: "2026-11-24T16:30:00Z".into(),
                ..Default::default()
            })
            .collect();
    }
    fn ss_bans_ensure(&mut self, cx: &mut Context<Self>) {
        if self.server_settings.as_ref().is_none_or(|s| s.bans.is_some()) {
            return;
        }
        let search = cx.new(|cx| TextInput::new(crate::i18n::tr("serverSettings.bans.searchPlaceholder"), false, cx));
        cx.subscribe(&search, |this, _, _: &Edited, cx| {
            if let Some(bs) = this.server_settings.as_mut().and_then(|s| s.bans.as_mut()) {
                bs.page = 0;
            }
            cx.notify();
        })
        .detach();
        let ban_input =
            cx.new(|cx| TextInput::new(crate::i18n::tr("serverSettings.bans.banInputPlaceholder"), false, cx));
        let reason =
            cx.new(|cx| TextInput::new(crate::i18n::tr("serverSettings.bans.banReasonPlaceholder"), false, cx));
        for input in [&ban_input, &reason] {
            cx.subscribe(input, |_, _, _: &Edited, cx| cx.notify()).detach();
            cx.subscribe(input, |this, _, _: &Submit, cx| this.ss_bans_commit(cx))
                .detach();
        }
        self.server_settings.as_mut().unwrap().bans = Some(BansState {
            rows: Vec::new(),
            loading: true,
            error: None,
            request: 0,
            search,
            search_open: false,
            page: 0,
            ban_input,
            reason,
            ban_at: None,
            seconds: 0,
            banning: false,
            unban: None,
            unbanning: false,
        });
        self.ss_bans_load(cx);
    }

    fn ss_bans_load(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let Some(bs) = state.bans.as_mut() else { return };
        bs.loading = true;
        bs.error = None;
        bs.request = crate::navigation::next_request_epoch();
        let request = bs.request;
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::get_banned_members(&api, &target, None),
            move |this, result, cx| {
                let Some(bs) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.bans.as_mut())
                    .filter(|b| b.request == request)
                else {
                    return;
                };
                bs.loading = false;
                match result {
                    Ok(response) => {
                        bs.rows = response.banned_members;
                        bs.rows.sort_by(|a, b| b.banned_at.cmp(&a.banned_at));
                        bs.page = 0;
                    }
                    Err(error) => bs.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
    }

    fn ss_bans_commit(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(1 << 2) {
            return;
        }
        let Some(bs) = state.bans.as_ref().filter(|b| !b.banning && b.ban_at.is_some()) else {
            return;
        };
        let Some(payload) = ban_payload(bs.ban_input.read(cx).text(), bs.reason.read(cx).text(), bs.seconds) else {
            return;
        };
        self.server_settings.as_mut().unwrap().bans.as_mut().unwrap().banning = true;
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::ban_member(&api, &target, &payload),
            move |this, result, cx| {
                let Some(bs) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.bans.as_mut())
                else {
                    return;
                };
                bs.banning = false;
                match result {
                    Ok(_) => {
                        bs.ban_at = None;
                        bs.seconds = 0;
                        bs.ban_input.update(cx, |i, cx| i.set_text("", cx));
                        bs.reason.update(cx, |i, cx| i.set_text("", cx));
                        this.toast(
                            crate::auth::ToastKind::Success,
                            crate::i18n::tr("serverSettings.bans.banSuccess"),
                            "",
                            cx,
                        );
                        this.ss_bans_load(cx);
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn ss_bans_unban(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(1 << 2) {
            return;
        }
        let Some(bs) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.bans.as_mut())
            .filter(|b| !b.unbanning)
        else {
            return;
        };
        let Some(user) = bs.unban.as_ref().map(|m| m.user_id) else {
            return;
        };
        bs.unbanning = true;
        let target = guild.clone();
        let reason = crate::i18n::tr("serverSettings.bans.unbanReason").to_owned();
        self.run_in_background(
            move |api| crate::rest::guilds::unban_member(&api, &target, user, Some(&reason)),
            move |this, result, cx| {
                let Some(bs) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.bans.as_mut())
                else {
                    return;
                };
                bs.unbanning = false;
                match result {
                    Ok(_) => {
                        bs.unban = None;
                        this.ss_bans_load(cx);
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn ss_bans_close_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(bs) = self.server_settings.as_mut().filter(|s| s.active == "bans").and_then(|s| s.bans.as_mut()) else {
            return false;
        };
        if bs.unban.is_some() {
            if !bs.unbanning {
                bs.unban = None;
                cx.notify();
            }
            return true;
        }
        if bs.ban_at.is_some() {
            if !bs.banning {
                bs.ban_at = None;
                bs.ban_input.update(cx, |i, cx| i.set_text("", cx));
                bs.reason.update(cx, |i, cx| i.set_text("", cx));
                cx.notify();
            }
            return true;
        }
        if bs.search_open {
            bs.search_open = false;
            bs.page = 0;
            bs.search.update(cx, |i, cx| i.set_text("", cx));
            cx.notify();
            return true;
        }
        false
    }

    pub(crate) fn ss_bans(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.ss_bans_ensure(cx);
        let bs = self.server_settings.as_ref().unwrap().bans.as_ref().unwrap();
        let tr = crate::i18n::tr;
        // React: the banned count rides on the description line ("… yönetin. • n yasaklanmış üye").
        let count_suffix = if bs.rows.is_empty() {
            String::new()
        } else {
            format!(
                ". • {}",
                crate::i18n::format("serverSettings.bans.bannedCount", &[("count", &bs.rows.len().to_string())])
            )
        };
        let section = crate::ui::SectionHeader::new(tr("serverSettings.bans.title"))
            .icon("icons/solar-shield-cross-bold-duotone.svg")
            .description(format!("{}{}", tr("serverSettings.bans.description"), count_suffix))
            .element();
        let mut page = div().w_full().flex().flex_col().gap(px(12.0));
        if bs.loading {
            return page
                .child(section)
                .child(
                    div()
                        .rounded(px(16.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(alpha(Theme::surface_raised(), 0.4))
                        .p(px(32.0))
                        .flex()
                        .justify_center()
                        .hover(|style| style.bg(Theme::interactive_hover()))
                        .child(crate::ui::spinner("ss-bans-loading", 28.0, Theme::text_muted())),
                )
                .into_any_element();
        }
        if let Some(error) = &bs.error {
            return page
                .child(section)
                .child(
                    div()
                        .rounded(px(16.0))
                        .border_1()
                        .border_color(alpha(tw::red_800(), 0.7))
                        .bg(alpha(tw::red_900(), 0.2))
                        .p(px(32.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .hover(|style| style.bg(alpha(tw::red_900(), 0.25)))
                        .child(div().text_color(tw::red_400()).child(error.clone()))
                        .child(
                            div().mt(px(16.0)).child(
                                Button::new("ss-bans-retry", tr("serverSettings.bans.retryButton"))
                                    .variant(ButtonVariant::Outline)
                                    .on_click(cx.listener(|this, _, _, cx| this.ss_bans_load(cx))),
                            ),
                        ),
                )
                .into_any_element();
        }
        let query = bs.search.read(cx).text().trim().to_lowercase();
        let rows = bs
            .rows
            .iter()
            .filter(|row| {
                query.is_empty()
                    || [
                        user_name(row.user.as_ref(), row.user_id),
                        row.user.as_ref().map(|u| u.username.clone()).unwrap_or_default(),
                        row.banned_reason.clone().unwrap_or_default(),
                        user_name(row.banned_by_user.as_ref(), row.banned_by),
                        row.banned_at.clone(),
                    ]
                    .iter()
                    .any(|v| v.to_lowercase().contains(&query))
            })
            .cloned()
            .collect::<Vec<_>>();
        let count = rows.len();
        let index = bs.page.min(count.saturating_sub(1) / 25);
        // React: ban button + search toggle sit on the header row's right side
        let mut actions = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .child(
                Button::new("ss-bans-new", tr("serverSettings.bans.banMember"))
                    .size(ButtonSize::Sm)
                    .icon("icons/solar-forbidden-bold-duotone.svg")
                    .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                        if let Some(bs) = this.server_settings.as_mut().and_then(|s| s.bans.as_mut()) {
                            bs.ban_at = Some(event.position());
                            bs.ban_input.read(cx).focus(window);
                            cx.notify();
                        }
                    })),
            );
        if bs.search_open {
            actions = actions
                .child(
                    div().w(px(208.0)).child(
                        Field::new("ss-bans-search", &bs.search)
                            .icon("icons/solar-magnifer-bold-duotone.svg")
                            .box_height(32.0),
                    ),
                )
                .child(
                    Button::new("ss-bans-search-close", "")
                        .icon("icons/lucide-x.svg")
                        .size(ButtonSize::Icon)
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.ss_bans_close_overlay(cx);
                        })),
                );
        } else if !bs.rows.is_empty() {
            actions = actions.child(
                Button::new("ss-bans-search-open", "")
                    .icon("icons/solar-magnifer-bold-duotone.svg")
                    .size(ButtonSize::Icon)
                    .variant(ButtonVariant::Ghost)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(bs) = this.server_settings.as_mut().and_then(|s| s.bans.as_mut()) {
                            bs.search_open = true;
                            bs.search.read(cx).focus(window);
                            cx.notify();
                        }
                    })),
            );
        }
        page = page.child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(16.0))
                .child(section)
                .child(actions),
        );
        if !query.is_empty() {
            page = page.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .rounded_full()
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(alpha(Theme::surface_overlay(), 0.6))
                            .px(px(12.0))
                            .py(px(4.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_secondary())
                            .child(icon("icons/solar-magnifer-bold-duotone.svg", 12.0, Theme::text_tertiary()))
                            .child(
                                div()
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .child(count.to_string()),
                            )
                            .child(tr("serverSettings.bans.resultsFound")),
                    )
                    .child(
                        div()
                            .id("ss-bans-show-all")
                            .cursor_pointer()
                            .rounded(px(6.0))
                            .px(px(10.0))
                            .py(px(4.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_tertiary())
                            .hover(|style| {
                                style.text_color(Theme::text_secondary()).bg(alpha(Theme::surface_overlay(), 0.6))
                            })
                            .child(tr("serverSettings.bans.showAll"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.ss_bans_close_overlay(cx);
                            })),
                    ),
            );
        }
        let mut table = div()
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(16.0))
            .border_1()
            .border_color(Theme::border_default())
            .overflow_hidden()
            .bg(alpha(Theme::surface_raised(), 0.4));
        if rows.is_empty() {
            table = table.child(
                div()
                    .p(px(48.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div().flex().items_center().justify_center().mb(px(16.0))
                            .child(icon("icons/solar-ghost-bold-duotone.svg", 64.0, Theme::text_muted())),
                    )
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_secondary())
                            .mb(px(8.0))
                            .child(tr(if query.is_empty() {
                                "serverSettings.bans.noBans"
                            } else {
                                "serverSettings.bans.noSearchResult"
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(Theme::text_tertiary())
                            .max_w(px(448.0))
                            .mb(px(24.0))
                            .child(if query.is_empty() {
                                tr("serverSettings.bans.noBansDesc").to_owned()
                            } else {
                                crate::i18n::format("serverSettings.bans.noSearchResultDesc", &[("query", &query)])
                            }),
                    )
                    .when(!query.is_empty(), |empty| {
                        empty.child(
                            div()
                                .id("ss-bans-empty-show-all")
                                .cursor_pointer()
                                .h(px(32.0))
                                .px(px(16.0))
                                .flex()
                                .items_center()
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(Theme::border_default())
                                .bg(alpha(Theme::surface_overlay(), 0.6))
                                .text_size(px(12.0))
                                .text_color(Theme::text_secondary())
                                .hover(|style| style.bg(alpha(Theme::surface_inset(), 0.6)))
                                .child(tr("serverSettings.bans.showAllButton"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ss_bans_close_overlay(cx);
                                })),
                        )
                    }),
            );
        } else {
            table = table.child(
                crate::ui::TableRow::header()
                    .child(crate::ui::TableHead::new(tr("serverSettings.bans.bannedMemberHeader")))
                    .child(crate::ui::TableHead::new(tr("serverSettings.bans.banReasonHeader")))
                    .child(crate::ui::TableHead::new(tr("serverSettings.bans.bannedByHeader")))
                    .child(crate::ui::TableHead::new(tr("serverSettings.bans.banDateHeader")).width(180.0))
                    .child(crate::ui::TableHead::new("").width(150.0)),
            );
            for row in rows.iter().skip(index * 25).take(25) {
                let name = user_name(row.user.as_ref(), row.user_id);
                let selected = row.clone();
                let reason = row
                    .banned_reason
                    .clone()
                    .unwrap_or_else(|| tr("serverSettings.bans.noReason").to_owned());
                table = table.child(
                    crate::ui::TableRow::new()
                        .child(
                            crate::ui::TableCell::new().child(
                                div()
                                    .min_w_0()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .size(px(32.0))
                                            .flex_none()
                                            .rounded_full()
                                            .bg(Theme::surface_inset())
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_size(px(14.0))
                                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                            .text_color(Theme::text_secondary())
                                            .child(crate::home::initial(&name)),
                                    )
                                    .child(user_cell(name, row.user.as_ref(), true)),
                            ),
                        )
                        .child(
                            crate::ui::TableCell::new().child(
                                div()
                                    .id(SharedString::from(format!("ss-ban-reason-{}", row.id)))
                                    .min_w_0()
                                    .max_w(px(320.0))
                                    .truncate()
                                    .text_size(px(14.0))
                                    .text_color(Theme::text_secondary())
                                    .simple_tooltip(
                                        SharedString::from(format!("ss-ban-reason-tip-{}", row.id)),
                                        reason.clone(),
                                    )
                                    .child(reason),
                            ),
                        )
                        .child(crate::ui::TableCell::new().child(user_cell(
                            user_name(row.banned_by_user.as_ref(), row.banned_by),
                            row.banned_by_user.as_ref(),
                            false,
                        )))
                        .child(
                            crate::ui::TableCell::new()
                                .width(180.0)
                                .child(date_cell(&row.id, &row.banned_at)),
                        )
                        .child(
                            crate::ui::TableCell::new().width(150.0).child(
                                div()
                                    .id(SharedString::from(format!("ss-unban-{}", row.user_id)))
                                    .cursor_pointer()
                                    .rounded(px(6.0))
                                    .border_1()
                                    .border_color(alpha(tw::green_500(), 0.2))
                                    .bg(alpha(tw::green_500(), 0.1))
                                    .px(px(12.0))
                                    .py(px(4.0))
                                    .text_size(px(12.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(tw::green_400())
                                    .hover(|style| {
                                        style.bg(alpha(tw::green_500(), 0.2)).border_color(alpha(tw::green_500(), 0.3))
                                    })
                                    .child(tr("serverSettings.bans.unban"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(bs) = this.server_settings.as_mut().and_then(|s| s.bans.as_mut()) {
                                            bs.unban = Some(selected.clone());
                                            cx.notify();
                                        }
                                    })),
                            ),
                        ),
                );
            }
        }
        let has_rows = !bs.rows.is_empty();
        page.child(table)
            .when(has_rows, |page| {
                page.child(
                div()
                    .mt(px(4.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(Theme::text_muted())
                            .child(crate::i18n::format(
                                "serverSettings.bans.membersShowing",
                                &[("count", &count.to_string())],
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                Button::new("ss-bans-prev", "")
                                    .icon("icons/lucide-chevron-left.svg")
                                    .variant(ButtonVariant::Outline)
                                    .disabled(index == 0)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(bs) = this.server_settings.as_mut().and_then(|s| s.bans.as_mut()) {
                                            bs.page = bs.page.saturating_sub(1);
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                Button::new("ss-bans-next", "")
                                    .icon("icons/lucide-chevron-right.svg")
                                    .variant(ButtonVariant::Outline)
                                    .disabled((index + 1) * 25 >= count)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(bs) = this.server_settings.as_mut().and_then(|s| s.bans.as_mut()) {
                                            bs.page += 1;
                                            cx.notify();
                                        }
                                    })),
                            ),
                    ),
                )
            })
            .into_any_element()
    }

    pub(super) fn ss_bans_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let bs = self.server_settings.as_ref()?.bans.as_ref()?;
        let tr = crate::i18n::tr;
        let close = cx.entity();
        if let Some(member) = &bs.unban {
            let name = user_name(member.user.as_ref(), member.user_id);
            return Some(
                ConfirmDialog::new("ss-unban-confirm", tr("serverSettings.bans.unbanTitle"))
                    .subject(name.clone())
                    .description(crate::i18n::format(
                        "serverSettings.bans.unbanConfirm",
                        &[("name", &name)],
                    ))
                    .subtitle(tr("serverSettings.bans.unbanIrreversible"))
                    .confirm_label(tr("serverSettings.bans.unban"))
                    .cancel_label(tr("serverSettings.bans.cancel"))
                    .icon("icons/solar-forbidden-bold-duotone.svg")
                    .loading(bs.unbanning)
                    .cancel_disabled(bs.unbanning)
                    .on_dismiss(move |_, cx| {
                        close.update(cx, |this, cx| {
                            this.ss_bans_close_overlay(cx);
                        })
                    })
                    .on_cancel(cx.listener(|this, _, _, cx| {
                        this.ss_bans_close_overlay(cx);
                    }))
                    .on_confirm(cx.listener(|this, _, _, cx| this.ss_bans_unban(cx)))
                    .into_any_element(),
            );
        }
        let at = bs.ban_at?;
        let view = cx.entity();
        let mut select =
            crate::ui::Select::new("ss-ban-delete", Some(SharedString::from(bs.seconds.to_string()))).full_width().compact(true);
        for seconds in [0, 3600, 86400, 604800, -1] {
            select = select.option(
                seconds.to_string(),
                crate::i18n::lookup(&format!("moderation.deleteBanMessagesOptions.{seconds}"))
                    .unwrap_or_default()
                    .to_owned(),
            );
        }
        let select = select.on_change(move |value, _, cx| {
            view.update(cx, |this, cx| {
                if let Some(bs) = this
                    .server_settings
                    .as_mut()
                    .and_then(|s| s.bans.as_mut())
                    .filter(|b| !b.banning)
                {
                    if let Ok(seconds) = value.parse() {
                        bs.seconds = seconds;
                        cx.notify();
                    }
                }
            })
        });
        Some(
            crate::ui::popover(at)
                .width(px(288.0))
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.ss_bans_close_overlay(cx);
                    })
                })
                .child(
                    div()
                        .p(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(crate::ui::dialog::dialog_title(
                            tr("serverSettings.bans.banMemberTitle"),
                            14.0,
                        ))
                        .child(crate::ui::dialog::dialog_description(
                            tr("serverSettings.bans.banMemberDesc"),
                            11.0,
                        ))
                        .child(Field::new("ss-ban-user", &bs.ban_input).box_height(32.0))
                        .child(Field::new("ss-ban-reason", &bs.reason).box_height(32.0))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .child(tr("moderation.deleteBanMessages")),
                        )
                        .child(select)
                        .when(bs.seconds != 0, |d| {
                            d.child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_muted())
                                    .child(tr("moderation.deleteBanMessagesWarning")),
                            )
                        })
                        .child(
                            Button::new(
                                "ss-ban-confirm",
                                tr(if bs.banning {
                                    "serverSettings.bans.banning"
                                } else {
                                    "serverSettings.bans.confirmBan"
                                }),
                            )
                            .variant(ButtonVariant::Destructive)
                            .size(ButtonSize::Sm)
                            .full_width()
                            .icon("icons/solar-forbidden-bold-duotone.svg")
                            .disabled(
                                bs.banning
                                    || ban_payload(bs.ban_input.read(cx).text(), bs.reason.read(cx).text(), bs.seconds)
                                        .is_none(),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.ss_bans_commit(cx))),
                        ),
                )
                .into_any_element(),
        )
    }
}

fn user_cell(name: String, user: Option<&BannedMemberUser>, strong: bool) -> AnyElement {
    let handle = format!("@{}", user.map(|u| u.username.as_str()).filter(|u| !u.is_empty()).unwrap_or("unknown"));
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .max_w(px(180.0))
        .child(
            div()
                .truncate()
                .text_size(px(14.0))
                .font(crate::theme::inter(if strong { FontWeight::MEDIUM } else { FontWeight::NORMAL }))
                .text_color(Theme::text_secondary())
                .child(name),
        )
        .child(
            div()
                .truncate()
                .text_size(px(12.0))
                .text_color(Theme::text_tertiary())
                .child(handle),
        )
        .into_any_element()
}

fn date_cell(id: &str, value: &str) -> AnyElement {
    use chrono::Datelike as _;
    let tr = crate::i18n::tr;
    let Some(local) = chrono::DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|d| d.with_timezone(&chrono::Local))
    else {
        return div().text_color(Theme::text_tertiary()).child("-").into_any_element();
    };
    let day = crate::dates::Ymd { y: local.year(), m: local.month(), d: local.day() };
    let date = crate::dates::label(day, crate::dates::DateStyle::Medium);
    // React: today / yesterday / n days / n weeks / n months, computed on whole days
    let days = (chrono::Local::now().date_naive() - local.date_naive()).num_days();
    let ago = if days <= 0 {
        tr("serverSettings.bans.today").to_owned()
    } else if days == 1 {
        tr("serverSettings.bans.yesterday").to_owned()
    } else if days < 7 {
        crate::i18n::format("serverSettings.bans.daysAgo", &[("count", &days.to_string())])
    } else if days < 30 {
        crate::i18n::format("serverSettings.bans.weeksAgo", &[("count", &(days / 7).to_string())])
    } else {
        crate::i18n::format("serverSettings.bans.monthsAgo", &[("count", &(days / 30).to_string())])
    };
    let time = local.format("%H:%M").to_string();
    let full = format!(
        "{} {}",
        crate::dates::label(day, crate::dates::DateStyle::LongWithWeekday),
        local.format("%H:%M:%S")
    );
    div()
        .id(SharedString::from(format!("ss-ban-date-{id}")))
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .simple_tooltip(SharedString::from(format!("ss-ban-date-tip-{id}")), full)
        .child(
            div()
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::text_secondary())
                .child(date),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(Theme::text_tertiary())
                .child(format!("{time} • {ago}")),
        )
        .into_any_element()
}
