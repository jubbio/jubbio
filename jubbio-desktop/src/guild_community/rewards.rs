use super::*;
use crate::guild_admin_tools::guild_action;
use crate::rest::types::emoji::GuildEmoji;
use crate::ui::{action_icons, Btn, BtnKind, Button, Field, SimpleTooltip};
const KINDS: [&str; 5] = [
    "participation",
    "placement",
    "first_task",
    "first_purchase",
    "bug_hunter",
];
#[derive(Deserialize)]
struct Trophy {
    id: String,
    kind: String,
    name: String,
    my_level: u32,
    total: u32,
}
#[derive(Deserialize)]
struct Catalog {
    manage: bool,
    trophies: Vec<Trophy>,
}

impl Catalog {
    fn allows_kind(&self, kind: &str) -> bool {
        KINDS.contains(&kind) && (matches!(kind, "placement" | "participation")
            || !self.trophies.iter().any(|item| item.kind == kind))
    }

    fn create_reason(&self, name: &str, kind: &str) -> Option<&'static str> {
        if !self.manage {
            Some("guildTools.trophyErrors.denied")
        } else if self.trophies.len() >= 50 {
            Some("guildTools.trophyErrors.limit")
        } else if !self.allows_kind(kind) {
            Some("guildTools.trophyErrors.rule")
        } else if name.trim().is_empty() {
            Some("guildTools.trophyName")
        } else if name.chars().count() > 64 {
            Some("guildTools.trophyErrors.invalid")
        } else {
            None
        }
    }

    fn can_create(&self, name: &str, kind: &str) -> bool {
        self.create_reason(name, kind).is_none()
    }
}

impl Trophy {
    fn action_reason(&self, action: &str, member: Option<i64>, value: &str, confirmed: bool) -> Option<&'static str> {
        let Some(member) = member.filter(|v| *v > 0) else { return Some("guildTools.member") };
        if self.award(action, member, value, confirmed).is_some() {
            return None;
        }
        Some(match (action, self.kind.as_str()) {
            ("revoke", _) => "guildTools.trophyErrors.notAwarded",
            ("award", "placement") => "guildTools.trophyErrors.place",
            ("award", "bug_hunter") => "guildTools.trophyErrors.reports",
            ("award", "first_purchase") => "guildTools.trophyErrors.purchase",
            _ => "guildTools.trophyErrors.invalid",
        })
    }

    fn award(&self, action: &str, member: i64, value: &str, confirmed: bool) -> Option<Value> {
        match action {
            "revoke" if self.total > 0 => award_payload(&self.kind, member, "", false, true),
            "award" => {
                let value = value.trim();
                if (self.kind == "bug_hunter" && (value.is_empty() || value.len() > 5
                        || value.starts_with('0') || !value.bytes().all(|c| c.is_ascii_digit())))
                    || (self.kind == "placement" && !matches!(value, "1" | "2" | "3")) {
                    return None;
                }
                award_payload(&self.kind, member, value, confirmed, false)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
#[test]
fn trophy_disabled_hints_track_the_same_rules_as_the_submitted_action() {
    let mut item = Trophy {
        id: "1".into(), kind: "first_purchase".into(), name: "Offer".into(), my_level: 0, total: 0,
    };
    assert_eq!(item.action_reason("award", None, "", true), Some("guildTools.member"));
    assert_eq!(item.action_reason("award", Some(9), "", false), Some("guildTools.trophyErrors.purchase"));
    assert_eq!(item.action_reason("award", Some(9), "", true), None);
    assert_eq!(item.action_reason("revoke", Some(9), "", true), Some("guildTools.trophyErrors.notAwarded"));
    item.total = 1;
    assert_eq!(item.action_reason("revoke", Some(9), "", false), None);
    item.kind = "bug_hunter".into();
    assert_eq!(item.action_reason("award", Some(9), "001", false), Some("guildTools.trophyErrors.reports"));
    assert_eq!(item.action_reason("award", Some(9), "10", false), None);
    let data = Catalog { manage: true, trophies: vec![item] };
    assert_eq!(data.create_reason("", "participation"), Some("guildTools.trophyName"));
    assert_eq!(data.create_reason("Another", "bug_hunter"), Some("guildTools.trophyErrors.rule"));
    assert_eq!(data.create_reason("Another", "placement"), None);
}

#[cfg(test)]
#[test]
fn trophy_controls_validate_the_latest_catalog_and_selected_member() {
    let mut data = Catalog { manage: true, trophies: Vec::new() };
    assert!(!data.can_create("  ", "participation"));
    assert!(!data.can_create("Task", "other"));
    assert!(data.can_create("Task", "first_task"));
    for (i, kind) in KINDS.into_iter().enumerate() {
        data.trophies.push(Trophy { id: (i + 1).to_string(), name: kind.into(), kind: kind.into(), total: 0, my_level: 0 });
        assert_eq!(data.can_create("New", kind), i < 2);
    }
    let rank = &data.trophies[1];
    for value in ["+1", "01", "4", ""] {
        assert!(rank.award("award", 9, value, false).is_none());
    }
    assert_eq!(rank.award("award", 9, "3", false).unwrap()["place"], 3);
    assert!(rank.award("revoke", 9, "", false).is_none());
    assert!(data.trophies[3].award("award", 9, "", false).is_none());
    let bug = &mut data.trophies[4];
    bug.total = 1;
    for value in ["+1", "01", "0", "100000", "3x", ""] {
        assert!(bug.award("award", 9, value, false).is_none());
    }
    assert_eq!(bug.award("award", 9, "99999", false).unwrap()["accepted_reports"], 99999);
    assert!(bug.award("award", 0, "1", false).is_none());
    assert_eq!(bug.award("revoke", 9, "", false).unwrap()["revoke"], true);
    data.manage = false;
    assert!(!data.can_create("New", "placement"));
    data.manage = true;
    data.trophies.resize_with(50, || Trophy {
        id: "6".into(), name: "Task".into(), kind: "participation".into(), total: 0, my_level: 0,
    });
    assert!(!data.can_create("New", "placement"));
}

#[derive(Clone)]
enum RewardView {
    Trophies,
    CopyEmoji(Option<String>),
}

impl RewardView {
    fn is_copy(&self) -> bool {
        matches!(self, Self::CopyEmoji(_))
    }
}

pub(super) struct Rewards {
    guild: String,
    token: u64,
    page: Page,
    busy: bool,
    refresh_pending: bool,
    error: Option<&'static str>,
    view: RewardView,
}

struct Selection {
    query: Entity<TextInput>,
    value: Entity<TextInput>,
    list: Vec<(i64, String)>,
    searched: String,
    chosen: Option<i64>,
    confirmed: bool,
    intent: Option<(&'static str, Value)>,
    id: String,
}

enum Page {
    Empty,
    Transfer {
        items: Vec<GuildEmoji>,
        emoji: Option<String>,
        target: Option<String>,
    },
    Catalog {
        data: Catalog,
        mode: CatalogMode,
        title: Entity<TextInput>,
        kind: &'static str,
        selected: Option<Selection>,
    },
}

fn trophy_error(error: &ApiError) -> &'static str {
    match error.code.as_deref() {
        Some("TROPHY_NOT_FOUND") => "guildTools.trophyErrors.missing",
        Some("TROPHY_MEMBER_BANNED") => "guildTools.trophyErrors.banned",
        Some("TROPHY_NOT_MEMBER") => "guildTools.trophyErrors.notMember",
        Some("TROPHY_BOT") => "guildTools.trophyErrors.bot",
        Some("TROPHY_ALREADY_AWARDED") => "guildTools.trophyErrors.already",
        Some("TROPHY_SAME_PLACE") => "guildTools.trophyErrors.samePlace",
        Some("TROPHY_SAME_LEVEL") => "guildTools.trophyErrors.sameLevel",
        Some("TROPHY_NOT_AWARDED") => "guildTools.trophyErrors.notAwarded",
        Some("TROPHY_TASK_REQUIRED") => "guildTools.trophyErrors.task",
        Some("TROPHY_INVALID_PLACE") => "guildTools.trophyErrors.place",
        Some("TROPHY_PURCHASE_REQUIRED") => "guildTools.trophyErrors.purchase",
        Some("TROPHY_REPORTS_REQUIRED") => "guildTools.trophyErrors.reports",
        Some("TROPHY_NAME_EXISTS") => "guildTools.trophyErrors.name",
        Some("TROPHY_RULE_EXISTS") => "guildTools.trophyErrors.rule",
        Some("TROPHY_LIMIT") => "guildTools.trophyErrors.limit",
        Some("GUILD_TOOL_DENIED") => "guildTools.trophyErrors.denied",
        Some("GUILD_2FA_REQUIRED") => "guildTools.trophyErrors.twoFactor",
        Some("GUILD_TOOL_INVALID") => "guildTools.trophyErrors.invalid",
        Some("GUILD_TOOLS_UNAVAILABLE") => "guildTools.trophyErrors.unavailable",
        _ => match error.status {
            Some(401) => "auth.sessionExpired",
            Some(429) => "contact.errors.rateLimit",
            None => "auth.networkError",
            _ => "guildTools.trophyErrors.unavailable",
        },
    }
}

fn label(kind: &str) -> String {
    crate::i18n::tr_dynamic(&format!("guildTools.{kind}")).to_owned()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CatalogMode {
    Collection,
    Manage,
    Create,
}

fn trophy_art(kind: &str) -> (&'static str, gpui::Rgba) {
    match kind {
        "placement" => (crate::ui::action_icons::TROPHY, gpui::rgb(0xfbbf24)),
        "first_task" => (crate::ui::action_icons::CHECKLIST, gpui::rgb(0x34d399)),
        "first_purchase" => ("icons/solar-bag-check-bold-duotone.svg", gpui::rgb(0xa78bfa)),
        "bug_hunter" => ("icons/solar-bug-bold-duotone.svg", gpui::rgb(0xfb7185)),
        _ => ("icons/solar-medal-ribbons-star-bold-duotone.svg", gpui::rgb(0x38bdf8)),
    }
}

fn trophy_emblem(kind: &str) -> gpui::Div {
    let (symbol, color) = trophy_art(kind);
    div().flex_none().size(px(40.)).rounded(px(12.)).flex().items_center().justify_center()
        .bg(crate::theme::alpha(color, 0.1))
        .child(crate::ui::icon(symbol, 22., color))
}

fn trophy_info(item: &Trophy) -> gpui::Div {
    let total = translate("guildTools.memberTotal", &[("total", &item.total.to_string())]);
    div()
        .flex()
        .items_center()
        .w_full()
        .px(px(14.))
        .py(px(12.))
        .gap(px(12.))
        .child(trophy_emblem(&item.kind))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    note(item.name.clone())
                        .truncate()
                        .text_size(px(14.))
                        .text_color(Theme::text_primary())
                        .font_weight(gpui::FontWeight::SEMIBOLD),
                )
                .child(
                    note(format!("{} · {total}", label(&item.kind)))
                        .text_size(px(12.))
                        .text_color(Theme::text_tertiary()),
                ),
        )
}

impl HomeView {
    pub(crate) fn member_trophies(
        &self,
        guild: Option<&str>,
        user: i64,
        surface: &'static str,
        palette: &crate::profile_theme::Palette,
    ) -> Option<gpui::Div> {
        let awards = self.stores.profiles.member_trophies(user, guild?)?;
        let mut tiles = div().id(SharedString::from(format!("{surface}-trophies")))
            .w_full().flex().flex_wrap().gap(px(6.)).max_h(px(82.)).overflow_y_scroll();
        let mut any = false;
        for award in awards {
            let Ok(item) = crate::rest::guilds::MemberTrophy::deserialize(award) else { continue };
            if !KINDS.contains(&item.kind.as_str()) || item.level == 0 || item.name.is_empty() { continue }
            let rank = match item.kind.as_str() {
                "placement" => Some(tr("guildTools.place")),
                "bug_hunter" => Some(tr("guildTools.level")),
                _ => None,
            };
            let mut rule = label(&item.kind);
            if let Some(rank) = rank {
                rule.push_str(&format!(" · {rank} {}", item.level));
            }
            let (symbol, color) = trophy_art(&item.kind);
            let key = format!("{surface}-trophy-{user}-{}", item.id);
            let tile = div().id(SharedString::from(key.clone()))
                .relative().flex_none().size(px(36.)).rounded(px(12.))
                .flex().items_center().justify_center().bg(crate::theme::alpha(color, 0.1))
                .hover(|s| s.bg(crate::theme::alpha(color, 0.18)))
                .child(crate::ui::icon(symbol, 20., color))
                .when(rank.is_some(), |d| d.child(
                    div().absolute().bottom_0().right_0().size(px(14.)).rounded_full()
                        .flex().items_center().justify_center().bg(palette.raised)
                        .text_size(px(10.)).font_weight(gpui::FontWeight::BOLD).text_color(color)
                        .child(item.level.to_string()),
                ))
                .simple_tooltip_at(key, [item.name, rule], crate::ui::Side::Top);
            tiles = tiles.child(tile);
            any = true;
        }
        any.then(|| div().w_full().flex_none().flex().flex_col().gap(px(6.))
            .child(div().text_size(px(12.)).font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(palette.secondary()).child(tr("guildTools.profileTrophies")))
            .child(tiles))
    }

    #[cfg(debug_assertions)]
    pub(crate) fn bench_emoji_destination(&mut self, guild: String) {
        if let Some(data) = self.data_mut() {
            for (id, name) in [("982", "Tasarım ekibi"), ("983", "Oyun topluluğu")] {
                data.guilds.push(crate::app_api::GuildSummary {
                    id: id.into(),
                    name: name.into(),
                    is_owner: Some(true),
                    permissions: Some((1_u64 << 42).to_string()),
                    ..Default::default()
                });
            }
        }
        let item = GuildEmoji { id: "978".into(), name: "merhaba".into(), available: true, ..Default::default() };
        self.guild_community.rewards = Some(Rewards {
            guild, token: 0, busy: false, refresh_pending: false, error: None,
            view: RewardView::CopyEmoji(Some(item.id.clone())),
            page: Page::Transfer { emoji: Some(item.id.clone()), items: vec![item], target: Some("982".into()) },
        });
    }

    #[cfg(debug_assertions)]
    pub(crate) fn bench_trophy_catalog(&mut self, guild: String, manage: bool, cx: &mut Context<Self>) {
        let trophies = ["Topluluk turnuvası", "Kış ligi", "İlk görev", "İlk alışveriş", "Hata avcısı"]
            .into_iter().enumerate().map(|(i, name)| Trophy {
                id: (i + 21).to_string(), name: name.to_owned(), kind: KINDS[i].into(),
                total: [82, 3, 194, 17, 12][i], my_level: [1, 0, 1, 0, 2][i],
            }).collect();
        self.guild_community.rewards = Some(Rewards {
            guild, token: 0, busy: false, refresh_pending: false, error: None, view: RewardView::Trophies,
            page: Page::Catalog {
                data: Catalog { manage: true, trophies },
                mode: if manage { CatalogMode::Manage } else { CatalogMode::Collection },
                selected: None, title: input("", tr("guildTools.trophyName"), 64, cx), kind: KINDS[0],
            },
        });
    }

    fn set_catalog_mode(&mut self, next: CatalogMode, cx: &mut Context<Self>) {
        self.update_rewards(
            |page| {
                if let Page::Catalog { mode, selected, .. } = page {
                    *mode = next;
                    *selected = None;
                }
            },
            cx,
        );
    }

    pub(crate) fn open_guild_trophies(&mut self, cx: &mut Context<Self>) {
        self.show_rewards(RewardView::Trophies, cx);
    }

    pub(crate) fn guild_trophies_open(&self, guild: &str) -> bool {
        self.guild_community.rewards.as_ref().is_some_and(|r| !r.view.is_copy() && r.guild == guild)
    }

    pub(crate) fn can_copy_guild_emoji(&self, guild: &str) -> bool {
        self.tools_online()
            && !self.has_server_preview()
            && self.channel_sidebar_guild().as_deref() == Some(guild)
            && self.guild_emoji_permitted(guild)
            && self.data().is_some_and(|data| data.guilds.iter().any(|dest| {
                dest.id != guild && self.resolved_guild_access(&dest.id).has(1 << 42)
            }))
    }

    pub(crate) fn open_guild_emoji_copy(&mut self, guild: &str, emoji_id: Option<String>, cx: &mut Context<Self>) {
        if self.can_copy_guild_emoji(guild) {
            self.close_emoji_picker(cx);
            self.show_rewards(RewardView::CopyEmoji(emoji_id), cx);
        }
    }

    fn rewards_available(&self, r: &Rewards) -> bool {
        #[cfg(debug_assertions)]
        if r.token == 0 && r.guild == "qa-guild" && self.channel_sidebar_guild().as_deref() == Some("qa-guild") {
            return true;
        }
        self.tools_online()
            && !self.has_server_preview()
            && self.channel_sidebar_guild().as_ref() == Some(&r.guild)
            && (!r.view.is_copy() || self.can_copy_guild_emoji(&r.guild))
    }

    fn update_rewards(&mut self, apply: impl FnOnce(&mut Page), cx: &mut Context<Self>) {
        let Some(r) = self.guild_community.rewards.as_mut().filter(|r| !r.busy) else {
            return;
        };
        r.error = None;
        apply(&mut r.page);
        cx.notify();
    }

    fn show_rewards(&mut self, view: RewardView, cx: &mut Context<Self>) {
        let emoji = view.is_copy();
        let Some(guild) = self.channel_sidebar_guild().filter(|g| valid_id(g)) else {
            return;
        };
        if !self.tools_online() || self.has_server_preview() || emoji && !self.can_copy_guild_emoji(&guild) {
            return;
        }
        let return_to_manage = self.guild_community.rewards.as_ref().is_some_and(|r| {
            r.guild == guild
                && matches!(
                    &r.page,
                    Page::Catalog {
                        mode: CatalogMode::Manage | CatalogMode::Create,
                        ..
                    }
                )
        });
        self.close_guild_tools(cx);
        let token = next_request_epoch();
        self.guild_community.rewards = Some(Rewards {
            guild: guild.clone(),
            token,
            page: Page::Empty,
            busy: emoji,
            refresh_pending: false,
            error: None,
            view,
        });
        if emoji {
            self.run_in_background(
                move |api| crate::rest::emojis::list_guild_emojis(&api, &guild),
                move |this, result, cx| {
                    let Some(r) = this.guild_community.rewards.as_mut().filter(|r| r.token == token) else {
                        return;
                    };
                    r.busy = false;
                    match result {
                        Ok(items) => {
                            let RewardView::CopyEmoji(requested) = &r.view else { return };
                            let items: Vec<_> = items.into_iter()
                                .filter(|v| v.available && valid_id(&v.id))
                                .filter(|v| requested.as_ref().is_none_or(|id| id == &v.id))
                                .collect();
                            r.page = Page::Transfer {
                                emoji: requested.clone().filter(|_| !items.is_empty()),
                                items,
                                target: None,
                            }
                        }
                        Err(_) => r.error = Some("common.error"),
                    }
                    cx.notify();
                },
                cx,
            );
        } else {
            self.load_trophy_catalog(return_to_manage, None, cx);
        }
        cx.notify();
    }

    pub(crate) fn refresh_trophy_catalog(&mut self, guild: &str, cx: &mut Context<Self>) {
        if self.guild_trophies_open(guild) {
            self.load_trophy_catalog(false, None, cx);
        }
    }

    fn load_trophy_catalog(&mut self, manage: bool, created: Option<String>, cx: &mut Context<Self>) {
        let Some(r) = self.guild_community.rewards.as_ref()
            .filter(|r| !r.view.is_copy() && self.rewards_available(r) && valid_id(&r.guild)) else { return };
        let (token, path) = (r.token, format!("/api/v1/guilds/{}/trophies", r.guild));
        let r = self.guild_community.rewards.as_mut().unwrap();
        if r.busy {
            r.refresh_pending = true;
            return;
        }
        r.busy = true;
        r.refresh_pending = false;
        r.error = None;
        self.run_in_background(
            move |api| api.silent_json::<Catalog>(Method::GET, &path, None),
            move |this, result, cx| {
                let Some(r) = this.guild_community.rewards.as_mut().filter(|r| r.token == token) else { return };
                r.busy = false;
                let repeat = r.refresh_pending;
                let mut choose = None;
                match result {
                    Ok(fresh) => {
                        choose = created.filter(|id| fresh.manage && fresh.trophies.iter().any(|t| t.id == *id));
                        if let Page::Catalog { data, mode, selected, kind, .. } = &mut r.page {
                            if !fresh.manage {
                                *mode = CatalogMode::Collection;
                                *selected = None;
                            } else if selected.as_ref().is_some_and(|s| !fresh.trophies.iter().any(|t| t.id == s.id)) {
                                *mode = CatalogMode::Manage;
                                *selected = None;
                            } else if let Some(s) = selected {
                                // A changed rank or recipient count invalidates an old confirmation.
                                s.intent = None;
                            }
                            if !fresh.allows_kind(kind) { *kind = KINDS[0]; }
                            *data = fresh;
                        } else {
                            let title = input("", tr("guildTools.trophyName"), 64, cx);
                            cx.subscribe(&title, |this, q, _: &Edited, cx| {
                                if let Some(r) = this.guild_community.rewards.as_mut().filter(|r|
                                    matches!(&r.page, Page::Catalog { title, .. } if title.entity_id() == q.entity_id())) {
                                    r.error = None;
                                    cx.notify();
                                }
                            }).detach();
                            r.page = Page::Catalog {
                                mode: if fresh.manage && manage { CatalogMode::Manage } else { CatalogMode::Collection },
                                data: fresh, title, kind: KINDS[0], selected: None,
                            };
                        }
                    }
                    Err(error) => {
                        r.page = Page::Empty;
                        r.error = Some(trophy_error(&error));
                    }
                }
                if let Some(id) = choose { this.choose_trophy(&id, cx); }
                if repeat { this.load_trophy_catalog(manage, None, cx); }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn reward_write(&mut self, method: Method, path: String, body: Option<Value>, cx: &mut Context<Self>) {
        let Some(r) = self
            .guild_community
            .rewards
            .as_ref()
            .filter(|r| !r.busy && self.rewards_available(r))
        else {
            return;
        };
        let (token, emoji) = (r.token, r.view.is_copy());
        self.guild_community.rewards.as_mut().unwrap().busy = true;
        cx.notify();
        self.run_in_background(
            move |api| api.silent_json::<Value>(method, &path, body.as_ref()),
            move |this, result, cx| {
                let Some(r) = this.guild_community.rewards.as_mut().filter(|r| r.token == token) else {
                    return;
                };
                r.busy = false;
                if let Err(error) = result {
                    r.error = Some(if emoji { "common.error" } else { trophy_error(&error) });
                    if let Page::Catalog { selected: Some(s), .. } = &mut r.page {
                        s.intent = None;
                    }
                    if r.refresh_pending { this.load_trophy_catalog(false, None, cx); }
                } else {
                    if emoji {
                        // Use the destination ID from the response. Gateway delivery is idempotent by ID.
                        if let (Page::Transfer { target: Some(target), .. }, Ok(created)) = (&r.page, result) {
                            if let Some(id) = created["id"].as_str().filter(|id| valid_id(id)).map(str::to_owned) {
                                this.stores.guild_emojis.entry(target.clone()).or_default().insert(id, created);
                            }
                        }
                        this.guild_community.rewards = None
                    } else {
                        let created = if matches!(&r.page, Page::Catalog { mode: CatalogMode::Create, .. }) {
                            result.ok().and_then(|value| crate::wire::id(&value["id"])).filter(|id| valid_id(id))
                        } else { None };
                        r.page = Page::Empty;
                        this.load_trophy_catalog(true, created, cx);
                    }
                    this.toast(crate::auth::ToastKind::Success, tr("guildTools.saved"), "", cx);
                }
                cx.notify();
            },
            cx,
        );
    }

    fn transfer_emoji(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.guild_community.rewards.as_ref() else {
            return;
        };
        let Page::Transfer {
            items,
            emoji: Some(id),
            target: Some(to),
        } = &r.page
        else {
            return;
        };
        if !self.rewards_available(r) || !items.iter().any(|e| &e.id == id && e.available)
            || !self.data().is_some_and(|d| d.guilds.iter().any(|g| g.id == *to))
            || !transfer_allowed(
                &r.guild,
                to,
                id,
                self.guild_emoji_permitted(&r.guild),
                self.resolved_guild_access(to).has(1 << 42),
            )
        {
            return;
        }
        self.reward_write(
            Method::POST,
            format!("/api/v1/guilds/{to}/tools/emoji"),
            Some(json!({"source_guild_id":r.guild,"emoji_id":id})),
            cx,
        )
    }

    fn new_trophy(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.guild_community.rewards.as_ref() else {
            return;
        };
        let Page::Catalog { data, title, kind, mode: CatalogMode::Create, .. } = &r.page else {
            return;
        };
        let name = title.read(cx).text().trim().to_owned();
        if !data.can_create(&name, kind) || !self.resolved_guild_access(&r.guild).has(1 << 5) {
            self.guild_community.rewards.as_mut().unwrap().error = Some("guildTools.trophyErrors.invalid");
            cx.notify();
            return;
        }
        self.reward_write(
            Method::POST,
            format!("/api/v1/guilds/{}/trophies", r.guild),
            Some(json!({"name":name,"kind":kind})),
            cx,
        )
    }

    fn choose_trophy(&mut self, id: &str, cx: &mut Context<Self>) {
        let query = input("", tr("guildTools.search"), 64, cx);
        cx.subscribe(&query, |this, q, _: &Edited, cx| {
            let Some(r) = this.guild_community.rewards.as_mut() else {
                return;
            };
            if let Page::Catalog { selected: Some(s), .. } = &mut r.page {
                if s.query.entity_id() != q.entity_id() {
                    return;
                }
                s.chosen = None;
                s.confirmed = false;
                s.intent = None;
                s.list.clear();
                s.searched.clear();
                r.error = None;
                cx.notify();
            }
        })
        .detach();
        let placement = self.guild_community.rewards.as_ref().is_some_and(|r| {
            matches!(&r.page, Page::Catalog { data, .. }
                if data.trophies.iter().any(|t| t.id == id && t.kind == "placement"))
        });
        let initial = if placement { "1" } else { "" };
        let value = input(initial, initial, 5, cx);
        cx.subscribe(&value, |this, q, _: &Edited, cx| {
            let Some(r) = this.guild_community.rewards.as_mut() else {
                return;
            };
            if let Page::Catalog { selected: Some(s), .. } = &mut r.page {
                if s.value.entity_id() == q.entity_id() {
                    s.intent = None;
                    r.error = None;
                    cx.notify();
                }
            }
        })
        .detach();
        self.update_rewards(
            |p| {
                if let Page::Catalog { selected, .. } = p {
                    *selected = Some(Selection {
                        id: id.to_string(),
                        query,
                        value,
                        list: vec![],
                        searched: String::new(),
                        chosen: None,
                        confirmed: false,
                        intent: None,
                    })
                }
            },
            cx,
        )
    }

    fn find_trophy_member(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self
            .guild_community
            .rewards
            .as_ref()
            .filter(|r| !r.busy && self.rewards_available(r))
        else {
            return;
        };
        let Page::Catalog {
            data,
            selected: Some(s),
            ..
        } = &r.page
        else {
            return;
        };
        let term = s.query.read(cx).text().trim().to_owned();
        if term.is_empty() || !data.manage {
            return;
        }
        let (target, token, copy) = (r.guild.clone(), r.token, term.clone());
        self.guild_community.rewards.as_mut().unwrap().busy = true;
        cx.notify();
        self.run_in_background(
            move |api| crate::rest::guilds::search_guild_members(&api, &target, &term, None),
            move |this, result, cx| {
                let Some(r) = this.guild_community.rewards.as_mut().filter(|r| r.token == token) else {
                    return;
                };
                r.busy = false;
                cx.notify();
                let Page::Catalog { selected: Some(s), .. } = &mut r.page else {
                    return;
                };
                if s.query.read(cx).text().trim() != copy {
                    if r.refresh_pending { this.load_trophy_catalog(false, None, cx); }
                    return;
                }
                r.error = result.is_err().then_some("common.error");
                s.searched = copy;
                s.chosen = None;
                s.confirmed = false;
                s.intent = None;
                s.list = result
                    .unwrap_or_default()
                    .into_iter()
                    .take(20)
                    .map(|v| (v.user_id, format!("@{} (#{})", v.username, v.user_id)))
                    .collect();
                if r.refresh_pending { this.load_trophy_catalog(false, None, cx); }
            },
            cx,
        );
    }

    fn prepare_reward(&mut self, action: &'static str, cx: &mut Context<Self>) {
        let Some(r) = self.guild_community.rewards.as_mut().filter(|r| !r.busy) else {
            return;
        };
        let Page::Catalog {
            data,
            selected: Some(s),
            ..
        } = &mut r.page
        else {
            return;
        };
        let Some(item) = data.trophies.iter().find(|t| t.id == s.id && data.manage) else {
            return;
        };
        let body = if action == "delete" {
            Some(Value::Null)
        } else {
            let Some(user) = s.chosen.filter(|id| s.list.iter().any(|(v, _)| v == id)) else {
                return;
            };
            item.award(action, user, s.value.read(cx).text().trim(), s.confirmed)
        };
        r.error = body.is_none().then_some(match item.kind.as_str() {
            "placement" => "guildTools.trophyErrors.place",
            "bug_hunter" => "guildTools.trophyErrors.reports",
            "first_purchase" => "guildTools.trophyErrors.purchase",
            _ => "guildTools.trophyErrors.invalid",
        });
        s.intent = body.map(|v| (action, v));
        cx.notify();
    }
    fn finish_reward(&mut self, cx: &mut Context<Self>) {
        let Some(r) = self.guild_community.rewards.as_ref() else {
            return;
        };
        let Page::Catalog {
            data,
            selected: Some(s),
            ..
        } = &r.page
        else {
            return;
        };
        let Some((action, body)) = &s.intent else { return };
        if !data.manage || !valid_id(&s.id) || !self.resolved_guild_access(&r.guild).has(1 << 5) {
            return;
        }
        let path = format!("/api/v1/guilds/{}/trophies/{}", r.guild, s.id);
        if *action == "delete" {
            self.reward_write(Method::DELETE, path, None, cx)
        } else {
            self.reward_write(Method::POST, format!("{path}/award"), Some(body.clone()), cx)
        }
    }

    fn award_form(&self, item: &Trophy, s: &Selection, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let summary = trophy_info(item).rounded(px(12.)).border_1().border_color(Theme::border_default())
            .bg(crate::theme::alpha(Theme::surface_overlay(), 0.4))
            .when(s.intent.is_none(), |d| d.child(
                crate::ui::IconButton::new("trophy-delete", action_icons::REMOVE)
                    .tooltip(tr("guildTools.delete")).disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.prepare_reward("delete", cx)))));
        let mut body = column().gap(px(16.)).child(summary);
        if let Some((action, value)) = &s.intent {
            let destructive = *action != "award";
            body = body.child(note(label(action)).text_color(Theme::text_primary())
                .font_weight(gpui::FontWeight::SEMIBOLD).text_size(px(14.)));
            if *action == "delete" {
                body = body.child(note(tr("guildTools.deleteHint")).text_color(Theme::status_error()));
            } else {
                let Some((_, member)) = s.list.iter().find(|(v, _)| Some(*v) == s.chosen) else {
                    return note(tr("common.error")).into_any_element();
                };
                body = body.child(row().child(crate::ui::icon(action_icons::MEMBERS, 16., Theme::text_secondary()))
                    .child(note(member.clone()).flex_1().min_w_0()));
                for (field, key) in [("place", "guildTools.place"), ("accepted_reports", "guildTools.bugHint")] {
                    if let Some(n) = value[field].as_i64() {
                        body = body.child(note(format!("{} · {n}", tr(key))));
                    }
                }
            }
            let cancel = button("award-cancel", tr("common.cancel"), busy, |this, cx| {
                this.update_rewards(|p| {
                    if let Page::Catalog { selected: Some(s), .. } = p { s.intent = None; }
                }, cx)
            }, cx).flat().into_div().debug_selector(|| "award-cancel".into()).h(px(40.)).flex_1();
            let confirm = guild_action("award-confirm", tr("guildTools.confirm"),
                if destructive { action_icons::REMOVE } else { action_icons::TROPHY },
                destructive, busy, |this, _, _, cx| this.finish_reward(cx), cx).h(px(40.)).flex_1();
            return body.child(row().child(cancel).child(confirm)).into_any_element();
        }

        let query_empty = s.query.read(cx).text().trim().is_empty();
        let query = div().id("trophy-query-frame").debug_selector(|| "trophy-query".into()).flex_1().min_w_0()
            .child(Field::new("trophy-query", &s.query).box_height(44.).icon(action_icons::MEMBERS));
        let search = button("trophy-search", tr("guildTools.search"), busy || query_empty, HomeView::find_trophy_member, cx)
            .flat().into_div().debug_selector(|| "trophy-search".into()).h(px(44.))
            .when(query_empty, |b| b.simple_tooltip("trophy-search-reason", tr("guildTools.search")));
        body = body.child(column().gap(px(8.)).child(note(tr("guildTools.member")))
            .child(div().flex().items_center().gap(px(8.)).child(query).child(search)));
        if !s.searched.is_empty() && s.list.is_empty() {
            body = body.child(note(tr("guildTools.empty")));
        }
        if !s.list.is_empty() {
            let mut options = column().gap(px(4.));
            for (user, label) in &s.list {
                let id = *user;
                let selected = s.chosen == Some(id);
                let reports = (item.kind == "bug_hunter" && !selected).then(|| s.value.clone());
                let choice = Button::frame(SharedString::from(format!("trophy-member-{id}")))
                    .debug_selector(|| format!("trophy-member-{id}")).w_full().h(px(38.))
                    .px(px(10.)).rounded(px(8.)).gap(px(8.))
                    .bg(if selected { Theme::accent_subtle() } else { Theme::surface_overlay() })
                    .child(note(label.clone()).flex_1().min_w_0().truncate())
                    .child(action_icons::choice_mark(selected))
                    .when(!busy, |b| jubbio_ui::focus::tabbable(b).cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(value) = &reports {
                                value.update(cx, |input, cx| input.clear(cx));
                            }
                            this.update_rewards(|p| {
                                if let Page::Catalog { selected: Some(s), .. } = p {
                                    s.chosen = Some(id);
                                    s.confirmed = false;
                                }
                            }, cx)
                        })));
                options = options.child(choice);
            }
            body = body.child(div().id("trophy-members").max_h(px(166.)).overflow_y_scroll().child(options));
        }
        match item.kind.as_str() {
            "placement" => {
                let mut choices = row();
                for (place, color) in [("1", gpui::rgb(0xfbbf24)), ("2", Theme::text_secondary()), ("3", gpui::rgb(0xfb923c))] {
                    let value = s.value.clone();
                    let selected = value.read(cx).text() == place;
                    choices = choices.child(Button::frame(SharedString::from(format!("trophy-place-{place}")))
                        .debug_selector(|| format!("trophy-place-{place}")).flex_1().h(px(44.)).rounded(px(8.)).gap(px(8.))
                        .bg(if selected { Theme::accent_subtle() } else { Theme::surface_overlay() })
                        .border_1().border_color(if selected { Theme::accent_primary() } else { Theme::border_subtle() })
                        .child(crate::ui::icon(action_icons::TROPHY, 20., color))
                        .child(note(place).text_color(Theme::text_primary()))
                        .when(!busy, |b| jubbio_ui::focus::tabbable(b).cursor_pointer()
                            .hover(|s| s.bg(Theme::interactive_hover()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                value.update(cx, |input, cx| input.set_text(place, cx));
                                this.update_rewards(|_| {}, cx);
                            }))));
                }
                body = body.child(column().gap(px(8.)).child(note(tr("guildTools.place"))).child(choices))
            }
            "bug_hunter" => {
                let text = s.value.read(cx).text();
                let reports = Field::new("trophy-reports", &s.value).box_height(44.).label(tr("guildTools.bugHint")).label_size(13.)
                    .when(!text.is_empty() && item.award("award", 1, text, false).is_none(),
                        |field| field.error(tr("guildTools.trophyErrors.reports")));
                body = body.child(reports);
            }
            "first_task" => body = body.child(note(tr("guildTools.taskHint"))),
            "first_purchase" => {
                body = body.child(row().p(px(12.)).rounded(px(12.))
                    .bg(crate::theme::alpha(Theme::surface_overlay(), 0.5))
                    .child(Switch::new("award-attest", s.confirmed).disabled(busy || s.chosen.is_none())
                        .on_toggle(cx.listener(|this, _, _, cx| {
                            this.update_rewards(|p| {
                                if let Page::Catalog { selected: Some(s), .. } = p { s.confirmed = !s.confirmed; }
                            }, cx)
                        })))
                    .child(note(tr("guildTools.purchaseHint")).flex_1().min_w_0()));
            }
            _ => (),
        }
        let mut actions = row().pt(px(16.)).border_t_1().border_color(Theme::border_subtle());
        for key in ["revoke", "award"] {
            let reason = item.action_reason(key, s.chosen, s.value.read(cx).text(), s.confirmed);
            let submit = Btn::new(SharedString::from(format!("trophy-{key}")), label(key)).height(40.)
                .kind(if key == "award" { BtnKind::Default } else { BtnKind::Danger })
                .when(key == "award", |b| b.icon(action_icons::TROPHY))
                .disabled(busy || reason.is_some())
                .when_some(reason, |b, key| b.disabled_reason(tr(key)))
                .on_click(cx.listener(move |this, _, _, cx| this.prepare_reward(key, cx)));
            actions = actions.child(div().flex_1().min_w(px(130.)).child(submit));
        }
        body.child(actions).into_any_element()
    }

    fn close_rewards(&mut self, cx: &mut Context<Self>) {
        self.guild_community.rewards = None;
        cx.notify();
    }
    pub(super) fn rewards_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let r = self.guild_community.rewards.as_ref()?;
        if !self.rewards_available(r) {
            self.guild_community.rewards = None;
            return None;
        }
        let (busy, copy) = (r.busy, r.view.is_copy());
        let mut body = column().gap(px(16.)).px(px(20.)).pb(px(20.));
        if busy && matches!(r.page, Page::Empty) {
            body = body.child(note(tr("common.loading")).py(px(16.)).text_center());
        }
        if let Some(e) = r.error {
            body = body.child(note(tr(e)).text_color(Theme::status_error())
                .border_1().border_color(crate::theme::alpha(Theme::status_error(), 0.2))
                .bg(crate::theme::alpha(Theme::status_error(), 0.1))
                .rounded(px(12.)).px(px(12.)).py(px(10.)));
        }
        match &r.page {
            Page::Empty => {
                if !busy {
                    let view = r.view.clone();
                    body = body.child(row().child(button(
                        "reward-retry",
                        tr("common.retry"),
                        false,
                        move |this, cx| this.show_rewards(view.clone(), cx),
                        cx,
                    )))
                }
            }
            Page::Transfer { items, emoji, target } => {
                let direct = matches!(&r.view, RewardView::CopyEmoji(Some(_)));
                let source = items.iter().find(|item| item.available && emoji.as_ref() == Some(&item.id));
                if items.is_empty() || direct && source.is_none() {
                    body = body.child(note(tr("chat.emojiNotFound")).py(px(16.)).text_center());
                } else {
                    if let Some(item) = source.filter(|_| direct) {
                        let image = if item.image_url.is_empty() { None } else { self.images.get_fit(&item.image_url, 64, cx) };
                        let preview = div().flex().items_center().gap(px(12.)).w_full().rounded(px(12.))
                            .bg(crate::theme::alpha(Theme::surface_inset(), 0.4)).p(px(12.))
                            .child(div().size(px(40.)).flex_none().flex().items_center().justify_center()
                                .when(image.is_none(), |d| d.child(crate::ui::icon(action_icons::EMOJI, 32., Theme::text_secondary())))
                                .children(image.map(|i| crate::media::picture(i, format!("emoji-{}", item.id))
                                    .size(px(40.)).object_fit(gpui::ObjectFit::Contain))))
                            .child(note(format!(":{}:", item.name)).text_color(Theme::text_primary())
                                .text_size(px(14.)).font_weight(gpui::FontWeight::SEMIBOLD).flex_1().min_w_0().truncate())
                            .child(crate::ui::icon(action_icons::CONFIRMED, 20., Theme::accent_primary_text()));
                        body = body.child(preview);
                    } else {
                        let heading = div().flex().items_center().gap(px(8.))
                            .child(note(tr("guildTools.chooseEmoji")).flex_1().min_w_0())
                            .when_some(source, |d, item| d.child(note(format!(":{}:", item.name)).truncate()
                                .text_size(px(12.)).text_color(Theme::accent_primary_text())));
                        let mut choices = row().gap(px(4.));
                        for item in items {
                            let id = item.id.clone();
                            let selected = emoji.as_ref() == Some(&id);
                            let image = if item.image_url.is_empty() { None } else { self.images.get_fit(&item.image_url, 64, cx) };
                            let choice = Button::frame(SharedString::from(format!("copy-{id}")))
                                .size(px(44.)).rounded(px(8.)).border_1().border_color(Theme::border_subtle())
                                .when(selected, |b| b.bg(Theme::accent_subtle()).border_color(Theme::accent_primary()))
                                .when(image.is_none(), |b| b.child(crate::ui::icon(action_icons::EMOJI, 24., Theme::text_secondary())))
                                .children(image.map(|i| crate::media::picture(i, format!("emoji-{id}"))
                                    .size(px(28.)).object_fit(gpui::ObjectFit::Contain)))
                                .simple_tooltip(format!("emoji-copy-name-{id}"), format!(":{}:", item.name))
                                .when(!busy, |el| jubbio_ui::focus::tabbable(el).cursor_pointer()
                                    .hover(|s| s.bg(Theme::surface_inset()))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.update_rewards(|p| {
                                            if let Page::Transfer { emoji, .. } = p {
                                                *emoji = Some(id.clone());
                                            }
                                        }, cx);
                                    })));
                            choices = choices.child(choice);
                        }
                        body = body.child(column().gap(px(8.)).child(heading)
                            .child(div().id("emoji-copy-options").w_full().max_h(px(208.)).overflow_y_scroll()
                                .rounded(px(12.)).p(px(8.)).bg(crate::theme::alpha(Theme::surface_base(), 0.5)).child(choices)));
                    }

                    // This menu lives in a deferred dialog. The target choices must stay in its
                    // layer so they remain clickable and scrollable with long server lists.
                    let mut guilds = column().gap(px(4.));
                    let mut valid_target = false;
                    for dest in self.data()?.guilds.iter()
                        .filter(|d| d.id != r.guild && self.resolved_guild_access(&d.id).has(1 << 42))
                    {
                        let id = dest.id.clone();
                        let selected = target.as_ref() == Some(&id);
                        valid_target |= selected;
                        let choice = Button::frame(SharedString::from(format!("destination-{id}")))
                            .debug_selector(|| format!("emoji-destination-{id}")).w_full().h(px(44.)).gap(px(10.))
                            .rounded(px(8.)).px(px(12.)).border_1()
                            .border_color(if selected { Theme::accent_border() } else { Theme::border_default() })
                            .bg(if selected { Theme::accent_subtle() } else { crate::theme::alpha(Theme::surface_inset(), 0.4) })
                            .child(note(dest.name.clone()).text_color(Theme::text_primary()).text_size(px(14.)).flex_1().min_w_0().truncate())
                            .child(action_icons::choice_mark(selected))
                            .when(!busy, |b| jubbio_ui::focus::tabbable(b).cursor_pointer()
                                .hover(|s| s.bg(Theme::interactive_hover()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.update_rewards(|p| {
                                        if let Page::Transfer { target, .. } = p {
                                            *target = Some(id.clone());
                                        }
                                    }, cx)
                                })));
                        guilds = guilds.child(choice);
                    }
                    let reason = if source.is_none() {
                        Some(tr("guildTools.chooseEmoji"))
                    } else if !valid_target {
                        Some(tr("guildTools.target"))
                    } else {
                        None
                    };
                    let submit = Btn::new("transfer-emoji", tr("guildTools.copy"))
                        .icon(action_icons::COPY)
                        .loading(busy)
                        .disabled(busy || reason.is_some())
                        .when_some(reason, |btn, reason| btn.disabled_reason(reason))
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.transfer_emoji(cx);
                        }));
                    body = body.child(column().gap(px(8.)).child(note(tr("guildTools.target")))
                        .child(div().id("emoji-copy-destinations").w_full().max_h(px(188.)).overflow_y_scroll().child(guilds)))
                        .child(submit);
                }
            }
            Page::Catalog {
                data,
                title,
                kind,
                selected,
                mode,
            } => {
                let manage = data.manage && self.resolved_guild_access(&r.guild).has(1 << 5);
                let managing = manage && *mode != CatalogMode::Collection;
                let creating = managing && *mode == CatalogMode::Create;
                let chosen = selected
                    .as_ref()
                    .filter(|_| managing)
                    .and_then(|s| data.trophies.iter().find(|t| t.id == s.id).map(|t| (t, s)));
                let mut bar = row().gap(px(if managing { 8. } else { 16. }));
                if managing {
                    let back = if creating || chosen.is_some() {
                        CatalogMode::Manage
                    } else {
                        CatalogMode::Collection
                    };
                    bar = bar
                        .child(
                            button(
                                "trophy-back",
                                tr("common.back"),
                                busy,
                                move |this, cx| this.set_catalog_mode(back, cx),
                                cx,
                            )
                            .icon("icons/solar-arrow-left-linear.svg")
                            .flat().into_div().debug_selector(|| "trophy-back".into()).h(px(36.)),
                        )
                        .child(
                            note(tr(if creating {
                                "guildTools.create"
                            } else {
                                "guildTools.manageTrophies"
                            }))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .flex_1(),
                        );
                    if !creating && chosen.is_none() {
                        bar = bar.child(
                            guild_action("trophy-create", tr("guildTools.create"), "icons/lucide-plus.svg",
                                false, busy || data.trophies.len() >= 50,
                                |this, _, _, cx| this.set_catalog_mode(CatalogMode::Create, cx), cx)
                            .when(data.trophies.len() >= 50, |b| b.simple_tooltip("trophy-limit", tr("guildTools.trophyErrors.limit"))),
                        );
                    }
                } else {
                    let count = data.trophies.iter().filter(|t| t.my_level > 0).count();
                    let fraction = count as f32 / data.trophies.len().max(1) as f32;
                    bar = bar.child(
                        div()
                            .flex_1()
                            .min_w(px(144.))
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(row().child(note(tr("guildTools.collection")).flex_1()).child(
                                note(format!("{count} / {}", data.trophies.len())).text_color(Theme::text_tertiary()),
                            ))
                            .child(
                                div()
                                    .h(px(6.))
                                    .w_full()
                                    .rounded_full()
                                    .bg(Theme::surface_inset())
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui::relative(fraction))
                                            .rounded_full()
                                            .bg(Theme::accent_primary()),
                                    ),
                            ),
                    );
                    if manage {
                        bar = bar.child(
                            button(
                                "trophy-manage",
                                tr("guildTools.manageTrophies"),
                                busy,
                                |this, cx| this.set_catalog_mode(CatalogMode::Manage, cx),
                                cx,
                            )
                            .icon(crate::ui::action_icons::SETTINGS)
                            .flat().into_div().debug_selector(|| "trophy-manage".into()).h(px(36.)).text_size(px(13.)),
                        );
                    }
                }
                body = body.child(bar);
                if let Some((item, s)) = chosen {
                    body = body.child(self.award_form(item, s, busy, cx));
                } else if creating {
                    let name = div().id("trophy-name-frame").debug_selector(|| "trophy-title".into())
                        .child(Field::new("trophy-title", title).icon(action_icons::TROPHY).box_height(44.));
                    body = body.child(column().gap(px(8.)).child(note(tr("guildTools.trophyName"))).child(name));
                    let mut rules = column().gap(px(0.)).rounded(px(12.)).overflow_hidden().border_1()
                        .border_color(Theme::border_default()).bg(crate::theme::alpha(Theme::surface_overlay(), 0.3));
                    for (index, key) in KINDS.into_iter().enumerate() {
                        let taken = !data.allows_kind(key);
                        let current = *kind == key;
                        rules = rules.child(
                            Button::frame(SharedString::from(format!("kind-{key}")))
                                .debug_selector(|| format!("kind-{key}"))
                                .w_full().gap(px(12.)).px(px(12.)).py(px(8.))
                                .when(index == 0, |b| b.rounded_t(px(11.)))
                                .when(index + 1 == KINDS.len(), |b| b.rounded_b(px(11.)))
                                .when(index != 0, |b| b.border_t_1().border_color(Theme::border_subtle()))
                                .when(current, |b| b.bg(Theme::accent_subtle()))
                                .child(trophy_emblem(key))
                                .child(note(label(key)).text_size(px(14.)).flex_1().min_w_0()
                                    .when(current, |d| d.text_color(Theme::text_primary())))
                                .when(current, |b| b.child(crate::ui::icon(action_icons::CONFIRMED, 20., Theme::accent_primary_text())))
                                .when(taken || busy, |b| b.opacity(0.45))
                                .when(taken, |b| b.simple_tooltip(format!("trophy-rule-{key}"), tr("guildTools.trophyErrors.rule")))
                                .when(!taken && !busy, |b| jubbio_ui::focus::tabbable(b).cursor_pointer()
                                    .hover(|s| s.bg(Theme::interactive_hover()))
                                    .on_click(cx.listener(move |this, _, _, cx| this.update_rewards(|p| {
                                        if let Page::Catalog { kind, .. } = p { *kind = key; }
                                    }, cx)))),
                        );
                    }
                    let reason = data.create_reason(title.read(cx).text().trim(), kind);
                    body = body.child(column().gap(px(8.)).child(note(tr("guildTools.rule"))).child(rules))
                        .child(Btn::new("new-trophy", tr("guildTools.create")).icon("icons/lucide-plus.svg")
                            .loading(busy).disabled(reason.is_some())
                            .when_some(reason, |b, key| b.disabled_reason(tr(key)))
                            .on_click(cx.listener(|this, _, _, cx| this.new_trophy(cx))));
                } else if data.trophies.is_empty() {
                    body = body.child(
                        column()
                            .items_center()
                            .py(px(30.))
                            .child(crate::ui::icon(
                                crate::ui::action_icons::TROPHY,
                                36.,
                                Theme::text_muted(),
                            ))
                            .child(note(tr("guildTools.noTrophies"))),
                    );
                } else {
                    let mut list = column()
                        .gap(px(0.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(crate::theme::alpha(Theme::surface_overlay(), 0.3));
                    for (i, item) in data.trophies.iter().enumerate() {
                        let id = item.id.clone();
                        let mut card = trophy_info(item)
                            .when(i == 0, |e| e.rounded_t(px(11.)))
                            .when(i + 1 == data.trophies.len(), |e| e.rounded_b(px(11.)))
                            .when(i > 0, |e| e.border_t_1().border_color(Theme::border_subtle()));
                        if managing {
                            let choice = card.child(crate::ui::icon("icons/lucide-chevron-right.svg", 18., Theme::text_tertiary()))
                                .id(SharedString::from(format!("trophy-choose-{id}")))
                                .debug_selector(|| format!("trophy-choose-{id}"))
                                .when(!busy, |row| jubbio_ui::focus::tabbable(row).cursor_pointer()
                                    .hover(|s| s.bg(Theme::interactive_hover()))
                                    .on_click(cx.listener(move |this, _, _, cx| this.choose_trophy(&id, cx))));
                            list = list.child(choice);
                            continue;
                        } else if item.my_level > 0 {
                            let earned = match item.kind.as_str() {
                                "placement" => format!("{} {}", tr("guildTools.place"), item.my_level),
                                "bug_hunter" => format!("{} {}", tr("guildTools.level"), item.my_level),
                                _ => tr("guildTools.earned").to_owned(),
                            };
                            card = card.child(
                                row()
                                    .gap(px(4.))
                                    .rounded_full()
                                    .px(px(8.))
                                    .py(px(4.))
                                    .bg(crate::theme::alpha(Theme::accent_primary(), 0.1))
                                    .child(crate::ui::icon(
                                        crate::ui::action_icons::CONFIRMED,
                                        16.,
                                        Theme::accent_primary_text(),
                                    ))
                                    .child(note(earned).text_size(px(12.)).text_color(Theme::accent_primary_text())),
                            );
                        }
                        list = list.child(card);
                    }
                    body = body.child(list);
                }
            }
        }
        let view = cx.entity();
        Some(
            Dialog::new("server-rewards")
                .priority(280)
                .max_width(if copy { 420. } else { 600. })
                .corner_radius(16.)
                .dismiss_on_click()
                .header(div().flex().items_center().gap(px(10.)).pl(px(20.)).pr(px(60.)).pt(px(20.)).pb(px(16.))
                    .child(crate::ui::icon(if copy { action_icons::EMOJI } else { action_icons::TROPHY },
                        22., if copy { Theme::text_tertiary() } else { crate::theme::tw::amber_400() }))
                    .child(dialog_title(tr(if copy { "guildTools.copy" } else { "guildTools.trophies" }), 18.)
                        .line_height(px(23.)).flex_1().min_w_0()))
                .child(body)
                .on_dismiss(move |_, cx| view.update(cx, |this, cx| this.close_rewards(cx)))
                .into_any_element(),
        )
    }
}
