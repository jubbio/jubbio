//! Server bans: React BannedMembersManagement, including the shared ban/unban controls.
use super::*;
use crate::input::Submit;
use crate::guild_admin_tools::{note, row, column};
use crate::i18n::tr;
use crate::rest::guilds::GetBannedMembersParams;
mod directory;
mod review;
use directory::{matches_ban, merge_page, search_term, PAGE_SIZE};
use crate::rest::guilds::{BanPayload, BannedMember, BannedMemberUser};
use crate::ui::{Button, ButtonSize, ButtonVariant, Field, SimpleTooltip};

pub struct BansState {
    rows: Vec<BannedMember>,
    loading: bool,
    error: Option<String>,
    request: u64,
    search: Entity<TextInput>,
    reviewing: bool,
    more: bool,
    queue: review::Queue,
    ban_input: Entity<TextInput>,
    reason: Entity<TextInput>,
    ban_at: Option<gpui::Point<gpui::Pixels>>,
    delete_seconds: i64,
    duration: i64,
    custom: [Entity<TextInput>; 3],
    banning: bool,
    unban: Option<BannedMember>,
    unbanning: bool,
}

impl BansState {
    fn duration_seconds(&self, cx: &gpui::App) -> Option<i64> {
        ban_seconds(self.duration, self.custom.each_ref().map(|field| field.read(cx).text()))
    }

    fn reset_form(&mut self, cx: &mut Context<HomeView>) {
        self.ban_at = None;
        self.duration = 0;
        self.delete_seconds = 0;
        for input in [&self.ban_input, &self.reason].into_iter().chain(&self.custom) {
            input.update(cx, |i, cx| i.set_text("", cx));
        }
    }

    pub(crate) fn bench_open_ban(&mut self) {
        self.ban_at = Some(gpui::point(px(460.0), px(120.0)));
    }
}

fn user_name(user: Option<&BannedMemberUser>, id: i64) -> String {
    user.and_then(|u| u.display_name.as_ref().filter(|s| !s.is_empty()).or_else(|| (!u.username.is_empty()).then_some(&u.username)))
        .cloned()
        .unwrap_or_else(|| crate::i18n::format("serverSettings.bans.userLabel", &[("id", &id.to_string())]))
}

const CUSTOM: i64 = -1;
const BAN_DURATIONS: [(&str, i64); 6] = [
    ("moderation.ban1h", 3600),
    ("moderation.ban1d", 86400),
    ("moderation.ban1w", 604800),
    ("moderation.ban1m", 2592000),
    ("moderation.banPermanent", 0),
    ("moderation.other", CUSTOM),
];

// Only an explicit permanent selection may omit the expiry.
fn ban_seconds(duration: i64, parts: [&str; 3]) -> Option<i64> {
    if duration != CUSTOM {
        return BAN_DURATIONS.iter().any(|(_, value)| *value == duration).then_some(duration);
    }
    if parts.iter().any(|value| !value.bytes().all(|byte| byte.is_ascii_digit())) { return None; }
    let [days, hours, minutes] = parts.map(|part| if part.is_empty() { Some(0) } else { part.parse::<u32>().ok() });
    let (days, hours, minutes) = (days?, hours?, minutes?);
    if hours >= 24 || minutes >= 60 {
        return None;
    }
    let seconds = i64::from(days) * 86400 + i64::from(hours * 3600 + minutes * 60);
    ban_deadline(seconds).map(|_| seconds)
}

fn ban_deadline(seconds: i64) -> Option<chrono::DateTime<chrono::Utc>> {
    let end = chrono::Utc::now().checked_add_signed(chrono::Duration::try_seconds(seconds)?)?;
    (seconds > 0 && chrono::Datelike::year(&end) <= 9999).then_some(end)
}

fn ban_payload(input: &str, reason: &str, delete_seconds: i64, duration: Option<i64>) -> Option<BanPayload> {
    let input = input.trim();
    if input.is_empty() || ![0, 3600, 86400, 604800, -1].contains(&delete_seconds) {
        return None;
    }
    let until = match duration? {
        0 => None,
        seconds => Some(ban_deadline(seconds)?.to_rfc3339()),
    };
    let numeric = input.bytes().all(|b| b.is_ascii_digit());
    let mut payload = BanPayload {
        reason: (!reason.trim().is_empty()).then(|| reason.trim().to_owned()),
        delete_message_seconds: Some(delete_seconds),
        until,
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
        bs.error = None;
        bs.queue = review::Queue::default();
        bs.rows = (0..3)
            .map(|index| BannedMember {
                id: index.to_string(),
                guild_id: "qa-guild".into(),
                user_id: 100 + index,
                user: Some(BannedMemberUser {
                    user_id: 100 + index,
                    username: format!("kullanici{index}"),
                    display_name: Some(format!("Örnek Üye {}", index + 1)),
                    ..Default::default()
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
                banned_until: match index {
                    1 => Some((chrono::Utc::now() + chrono::Duration::hours(27)).to_rfc3339()),
                    2 => Some((chrono::Utc::now() + chrono::Duration::minutes(46)).to_rfc3339()),
                    _ => None,
                },
                ..Default::default()
            })
            .collect();
    }
    /// Offline fixtures are deliberately scoped to the benchmark server.
    #[cfg(debug_assertions)]
    pub(crate) fn ss_bans_review_fixture(&mut self, cx: &mut Context<Self>) {
        let Some(settings) = self.server_settings.as_mut().filter(|s| s.guild_id == "qa-guild") else { return };
        settings.active = "bans";
        let Some(bs) = settings.bans.as_mut() else { return };
        let mode = std::env::var("JUBBIO_PARITY").unwrap_or_default();
        bs.reviewing = mode.starts_with("bans-appeals");
        let items = bs.rows.iter().skip(1).enumerate().map(|(i, m)| directory::Pending {
            id: (i + 80).to_string(), guild_id: "qa-guild".to_owned(), user_id: m.user_id,
            active: true, decision: "pending".to_owned(), ban: Some(m.clone()),
            created_at: Some("2026-12-30T14:30:00Z".to_owned()),
            reason: if i == 0 { "Etkinlik duyurusunu yanlışlıkla iki kez gönderdim. Yasağımı tekrar değerlendirebilir misiniz?" }
                else { "Yasağın hangi mesajla ilgili olduğunu öğrenmek istiyorum." }.to_owned(),
        }).collect();
        bs.queue.refresh(items, false, cx);
        if mode.ends_with("-empty") || mode.ends_with("-loading") || mode.ends_with("-error") {
            bs.rows.clear();
            bs.queue.rows.clear();
        }
        if mode.ends_with("-loading") { bs.loading = true; bs.queue.loading = true; }
        if mode.ends_with("-error") { bs.error = Some(String::new()); bs.queue.failed = true; }
        if mode == "bans-search" { bs.search.update(cx, |input, cx| input.set_text("@kullanici1", cx)); }
        if mode == "bans-new" { bs.bench_open_ban(); }
        cx.notify();
    }

    fn ss_bans_ensure(&mut self, cx: &mut Context<Self>) {
        if self.server_settings.as_ref().is_none_or(|s| s.bans.is_some()) {
            return;
        }
        let search = cx.new(|cx| TextInput::new(crate::i18n::tr("serverSettings.bans.banSearch"), false, cx));
        cx.subscribe(&search, |_, _, _: &Edited, cx| cx.notify()).detach();
        let ban_input =
            cx.new(|cx| TextInput::new(crate::i18n::tr("serverSettings.bans.banInputPlaceholder"), false, cx));
        let reason =
            cx.new(|cx| TextInput::new(crate::i18n::tr("serverSettings.bans.banReasonPlaceholder"), false, cx));
        let custom = [7, 2, 2].map(|len| {
            cx.new(|cx| TextInput::new("0", false, cx).with_digits_only().with_max_len(len).with_text_size(14.0))
        });
        for input in [&ban_input, &reason].into_iter().chain(&custom) {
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
            reviewing: false,
            more: false,
            queue: review::Queue::default(),
            ban_input,
            reason,
            ban_at: None,
            duration: 0,
            custom,
            delete_seconds: 0,
            banning: false,
            unban: None,
            unbanning: false,
        });
        if self.server_settings.as_ref().is_some_and(|s| s.active == "bans") { self.ss_bans_load(cx); }
    }

    pub(crate) fn ss_bans_load(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else { return };
        if !self.resolved_guild_access(&state.guild_id).has(1 << 2) || !self.tools_online() {
            if let Some(bs) = self.server_settings.as_mut().and_then(|s| s.bans.as_mut()) {
                bs.loading = false;
                bs.request = crate::navigation::next_request_epoch();
                bs.error = Some(tr("common.offline").to_owned());
                bs.queue.interrupt();
                cx.notify();
            }
            return;
        }
        self.ss_bans_page(0, cx);
        self.ss_bans_reviews_load(cx);
        cx.notify();
    }

    fn ss_bans_page(&mut self, offset: usize, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else { return };
        if !self.resolved_guild_access(&state.guild_id).has(1 << 2) || !self.tools_online() { return; }
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let Some(bs) = self.server_settings.as_mut().and_then(|s| s.bans.as_mut()) else { return };
        if offset > 0 && (bs.loading || !bs.more || offset != bs.rows.len()) { return; }
        bs.loading = true;
        bs.error = None;
        bs.request = crate::navigation::next_request_epoch();
        let request = bs.request;
        let target = guild.clone();
        let params = GetBannedMembersParams { limit: Some((PAGE_SIZE + 1) as i64), offset: Some(offset as i64) };
        self.run_in_background(
            move |api| crate::rest::guilds::get_banned_members(&api, &target, Some(&params)),
            move |this, result, cx| {
                let Some(bs) = this.server_settings.as_mut().filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.bans.as_mut()).filter(|b| b.request == request) else { return };
                bs.loading = false;
                match result {
                    Ok(response) => bs.more = merge_page(&mut bs.rows, &guild, offset, response.banned_members),
                    Err(error) => bs.error = Some(error.message),
                }
                cx.notify();
            }, cx,
        );
        cx.notify();
    }

    fn ss_bans_commit(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if state.active != "bans" || !self.tools_online() || !self.resolved_guild_access(&guild).has(1 << 2) {
            return;
        }
        let Some(bs) = state.bans.as_ref().filter(|b| !b.banning && b.ban_at.is_some()) else {
            return;
        };
        let Some(payload) = ban_payload(
            bs.ban_input.read(cx).text(),
            bs.reason.read(cx).text(),
            bs.delete_seconds,
            bs.duration_seconds(cx),
        ) else {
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
                        bs.reset_form(cx);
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
        if state.active != "bans" || !self.tools_online() || !self.resolved_guild_access(&guild).has(1 << 2) {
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
                        this.toast(crate::auth::ToastKind::Success, tr("serverSettings.bans.unbanSuccess"), "", cx);
                        this.ss_bans_load(cx);
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, tr("serverSettings.bans.unbanFailed"), &error.message, cx),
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
                bs.reset_form(cx);
                cx.notify();
            }
            return true;
        }
        if !bs.search.read(cx).text().is_empty() {
            bs.search.update(cx, |i, cx| i.set_text("", cx));
            cx.notify();
            return true;
        }
        false
    }

    pub(crate) fn ss_bans(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.ss_bans_ensure(cx);
        let Some(state) = self.server_settings.as_ref() else { return div().into_any_element() };
        let Some(bs) = state.bans.as_ref() else { return div().into_any_element() };
        let locale = crate::i18n::language();
        let query = bs.search.read(cx).text().to_owned();
        let term = search_term(&query, locale);
        let reviewing = bs.reviewing;
        let queue = &bs.queue;
        let busy = bs.loading || queue.busy();
        let loading = if reviewing { queue.loading } else { bs.loading };
        let failed = if reviewing { queue.failed } else { bs.error.is_some() };
        let more = bs.more;
        let offset = bs.rows.len();
        // React's container steps: the table from 45rem, tabs and search on one line from 40rem.
        let width = self.ss_content_width();
        let narrow = width < 720.;
        let compact = width < 640.;
        let members: Vec<_> = bs.rows.iter().filter(|m| !reviewing && matches_ban(m.user_id, Some(m), &term, locale))
            .cloned().collect();
        let requests: Vec<_> = queue.rows.iter().filter_map(|entry| {
            let member = entry.item.matching_ban(&bs.rows);
            (reviewing && matches_ban(entry.item.user_id, member, &term, locale)).then(|| (entry.clone(), member.cloned()))
        }).collect();
        let timed = members.iter().chain(requests.iter().filter_map(|(r, m)| if r.expanded { m.as_ref() } else { None }))
            .any(|member| crate::guild_admin_tools::ban_active(member.banned_until.as_deref()));
        let action = crate::guild_admin_tools::guild_action(
            "ss-bans-new", tr("serverSettings.bans.banMember"), "icons/solar-forbidden-bold-duotone.svg",
            false, false, |this, event, window, cx| {
                if let Some(bs) = this.server_settings.as_mut().and_then(|s| s.bans.as_mut()) {
                    bs.ban_at = Some(event.position());
                    bs.ban_input.read(cx).focus(window);
                    cx.notify();
                }
            }, cx,
        ).min_h(px(32.)).text_size(px(12.)).line_height(px(16.)).px(px(10.)).gap(px(6.));
        let mut page = column().gap(px(16.)).min_w_0()
            .child(row().justify_between().gap(px(12.))
                .child(note(tr("serverSettings.bans.overview")).min_w(px(144.)).flex_1().text_size(px(14.)))
                .child(action));
        let mut tabs = row().gap(px(4.)).p(px(4.)).rounded(px(12.)).bg(alpha(Theme::surface_overlay(), 0.7))
            .when(compact, |d| d.w_full());
        for (review, label, symbol, count, more) in [
            (false, "serverSettings.bans.membersTab", "icons/solar-forbidden-bold-duotone.svg",
                (!bs.loading || !bs.rows.is_empty()).then_some(offset).filter(|_| bs.error.is_none()), bs.more),
            (true, "serverSettings.bans.appealsTab", "icons/solar-letter-bold-duotone.svg",
                (!queue.rows.is_empty()).then_some(queue.rows.len()), queue.more),
        ] {
            let active = review == reviewing;
            tabs = tabs.child(div().id(if review { "ss-bans-reviews" } else { "ss-bans-members" })
                .debug_selector(|| (if review { "ss-bans-reviews" } else { "ss-bans-members" }).into())
                .flex().items_center().gap(px(8.)).min_h(px(32.)).px(px(12.)).py(px(4.)).rounded(px(8.))
                .text_size(px(13.)).font(crate::theme::inter(FontWeight::SEMIBOLD))
                .text_color(if active { Theme::text_primary() } else { Theme::text_tertiary() })
                .when(compact, |d| d.flex_auto().justify_center())
                .when(active, |d| d.bg(Theme::surface_inset()))
                .when(!active, |d| d.cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()).text_color(Theme::text_primary())))
                .child(icon(symbol, 16., Theme::text_secondary())).child(tr(label))
                .when_some(count, |tab,count| tab.child(div().rounded(px(6.)).px(px(6.)).text_size(px(12.))
                    .bg(if review { Theme::accent_primary() } else { alpha(Theme::surface_base(), 0.6) })
                    .text_color(if review { Theme::on_accent_button() } else { Theme::text_secondary() })
                    .child(format!("{count}{}", if more { "+" } else { "" }))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(bs) = this.server_settings.as_mut().and_then(|s| s.bans.as_mut()).filter(|b| b.reviewing != review) {
                        bs.reviewing = review;
                        bs.search.update(cx, |f,cx| f.set_text("",cx));
                        cx.notify();
                    }
                })));
        }
        let search = div().flex().items_center().gap(px(6.)).flex_1().min_w(px(184.))
            .map(|d| if compact { d.max_w_full() } else { d.max_w(px(290.)) })
            .child(div().flex_1().min_w_0().child(Field::new("ss-bans-search", &bs.search)
                .icon("icons/solar-magnifer-bold-duotone.svg").box_height(36.)))
            .when(!query.is_empty(), |d| d.child(Button::new("ss-bans-clear", "").size(ButtonSize::Icon)
                .icon("icons/lucide-x.svg").variant(ButtonVariant::Ghost).on_click(cx.listener(|this,_,_,cx| {
                    this.ss_bans_close_overlay(cx);
                }))))
            .child(div().id("ss-bans-reload-tip").simple_tooltip("ss-bans-reload-tooltip", tr("serverSettings.bans.reload"))
                .child(Button::frame("ss-bans-reload").size(px(36.)).flex_none().rounded(px(8.))
                    .map(|b| if busy {
                        b.opacity(0.5).child(jubbio_ui::spinning("ss-bans-reload-spin", "icons/solar-refresh-linear.svg", 16., Theme::text_tertiary()))
                    } else {
                        jubbio_ui::focus::tabbable(b).cursor_pointer().hover(|s| s.bg(Theme::interactive_hover()))
                            .child(icon("icons/solar-refresh-linear.svg", 16., Theme::text_tertiary()))
                            .on_click(cx.listener(|this,_,_,cx| this.ss_bans_load(cx)))
                    })));
        page = page.child(row().justify_between().w_full().gap(px(12.)).child(tabs).child(search));
        if timed { self.ban_countdown_tick(cx); }
        if failed {
            page = page.child(row().justify_between().rounded(px(12.)).px(px(16.)).py(px(12.)).bg(alpha(tw::red_500_v4(), 0.1))
                .child(note(tr(if reviewing { "serverSettings.bans.appealsError" } else { "serverSettings.bans.loadError" }))
                    .text_size(px(14.)).line_height(px(20.)).text_color(tw::red_400_v4()))
                .child(Button::new("ss-bans-retry", tr("serverSettings.bans.retryButton")).size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost).disabled(busy).on_click(cx.listener(|this,_,_,cx| this.ss_bans_load(cx)))
                    .into_div().text_color(tw::red_400_v4())));
        } else if members.is_empty() && requests.is_empty() {
            let (title, desc, symbol) = if !term.is_empty() {
                ("serverSettings.bans.noSearchResult", "serverSettings.bans.noSearchResultDesc", "icons/solar-magnifer-bold-duotone.svg")
            } else if reviewing {
                ("serverSettings.bans.noAppeals", "serverSettings.bans.noAppealsDesc", "icons/solar-letter-opened-linear.svg")
            } else {
                ("serverSettings.bans.noBans", "serverSettings.bans.noBansDesc", "icons/solar-shield-check-linear.svg")
            };
            let empty = column().gap(px(8.)).items_center().rounded(px(16.)).border_1().border_color(Theme::border_default())
                .bg(alpha(Theme::surface_raised(), 0.4)).py(px(48.)).px(px(16.)).text_center();
            page = page.child(if loading {
                empty.child(crate::ui::spinner("ss-bans-loading", 20., Theme::text_muted())).child(note(tr("common.loading")))
            } else {
                empty.child(icon(symbol, 40., Theme::text_muted()))
                    .child(subtitle(title).text_color(Theme::text_primary()).text_size(px(14.)))
                    .child(note(crate::i18n::format(desc, &[("query", &query)])).max_w(px(448.)).text_color(Theme::text_tertiary()))
                    .when(!term.is_empty(), |d| d.child(Button::new("ss-bans-show-all", tr("serverSettings.bans.showAllButton"))
                        .variant(ButtonVariant::Secondary).size(ButtonSize::Sm)
                        .on_click(cx.listener(|this, _, _, cx| { this.ss_bans_close_overlay(cx); }))))
            });
        }
        if reviewing {
            for (review, member) in requests {
                page = page.child(self.ss_appeal_card(review, member.as_ref(), loading || failed, width, cx));
            }
        } else {
            if !members.is_empty() { page = page.child(self.ss_ban_rows(&members, narrow, cx)); }
            if more {
                page = page.child(row().justify_center().child(Button::new("ss-bans-more", tr("serverSettings.bans.more"))
                    .variant(ButtonVariant::Secondary).size(ButtonSize::Sm).disabled(loading)
                    .on_click(cx.listener(move |this, _, _, cx| this.ss_bans_page(offset, cx)))));
            }
        }
        page.into_any_element()
    }

    fn ss_ban_identity(&mut self, id: i64, user: Option<&BannedMemberUser>, cx: &mut Context<Self>) -> gpui::Div {
        let name = user_name(user, id);
        let avatar = self.avatar(user.and_then(|u| u.avatar_url.as_deref()), &name, 36., 14., cx);
        let handle = user.map(|u| u.username.as_str()).filter(|s| !s.is_empty())
            .map(|v| format!("@{v}")).unwrap_or_else(|| format!("#{id}"));
        div().min_w_0().flex_1().flex().items_center().gap(px(12.))
            .child(crate::profile_effects::avatar(id, 36., avatar, false))
            .child(div().min_w_0().flex_1()
                .child(div().truncate().text_size(px(14.)).text_color(Theme::text_primary())
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .child(crate::name_style::name_without_tag(Some(id), name)))
                .child(note(handle).truncate().text_size(px(12.)).text_color(Theme::text_tertiary())))
    }

    fn ss_ban_rows(&mut self, members: &[BannedMember], narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut table = column().gap(px(0.)).rounded(px(16.)).border_1().border_color(Theme::border_default())
            .overflow_hidden().bg(alpha(Theme::surface_raised(), 0.4));
        if !narrow {
            table = table.child(div().flex().items_center().gap(px(16.)).px(px(16.)).py(px(12.))
                .bg(alpha(Theme::surface_overlay(), 0.5))
                .child(ban_cell(subtitle("serverSettings.bans.bannedMemberHeader"), 1.1))
                .child(ban_cell(subtitle("serverSettings.bans.banReasonHeader"), 1.55))
                .child(ban_cell(subtitle("guildTools.banEnd"), 1.))
                .child(div().w(px(140.))));
        }
        for (index, member) in members.iter().enumerate() {
            let selected = member.clone();
            let identity = self.ss_ban_identity(member.user_id, member.user.as_ref(), cx);
            let release = Button::new(SharedString::from(format!("ss-unban-{}", member.user_id)), tr("serverSettings.bans.removeBan"))
                .size(ButtonSize::Sm).variant(ButtonVariant::Ghost).flat()
                .icon("icons/solar-shield-check-bold-duotone.svg")
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(bs) = this.server_settings.as_mut().and_then(|s| s.bans.as_mut()).filter(|b| !b.unbanning) {
                        bs.unban = Some(selected.clone());
                        cx.notify();
                    }
                })).into_div().text_size(px(12.)).rounded(px(8.))
                .bg(Theme::surface_overlay()).text_color(Theme::text_secondary())
                .font(crate::theme::inter(FontWeight::SEMIBOLD));
            let deadline = crate::guild_admin_tools::ban_deadline(member.banned_until.as_deref());
            let details = ban_penalty(member);
            let entry = div().debug_selector(|| format!("ss-ban-row-{}", member.user_id))
                .w_full().min_w_0().flex().gap(px(16.)).p(px(16.))
                .when(index > 0 || !narrow, |d| d.border_t_1().border_color(Theme::border_default()))
                .hover(|s| s.bg(Theme::interactive_hover()));
            table = table.child(if narrow {
                entry.flex_col().gap(px(12.))
                    .child(row().w_full().child(identity.min_w(px(114.))).child(release))
                    .child(details)
                    .child(row().child(subtitle("guildTools.banEnd")).child(div().child(deadline)))
            } else {
                entry.items_center().child(ban_cell(identity, 1.1))
                    .child(ban_cell(div().child(details), 1.55))
                    .child(ban_cell(div().child(deadline), 1.))
                    .child(div().w(px(140.)).flex().flex_none().justify_end().child(release))
            });
        }
        table.into_any_element()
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
                    .confirm_label(tr(if bs.unbanning { "serverSettings.bans.unbanning" } else { "serverSettings.bans.unban" }))
                    .cancel_label(tr("serverSettings.bans.cancel"))
                    .icon("icons/solar-shield-check-bold-duotone.svg")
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
        // Both option lists are painted outside the popover's bounds.
        let duration_bounds = std::rc::Rc::new(std::cell::Cell::new(None));
        let deletion_bounds = std::rc::Rc::new(std::cell::Cell::new(None));
        let mut duration = crate::ui::Select::new("ss-ban-duration", Some(SharedString::from(bs.duration.to_string())))
            .popup_bounds(duration_bounds.clone())
            .disabled(bs.banning)
            .full_width()
            .compact(true);
        for (label, seconds) in BAN_DURATIONS {
            duration = duration.option(seconds.to_string(), tr(label));
        }
        let view = cx.entity();
        let duration = duration.on_change(move |value, _, cx| {
            view.update(cx, |this, cx| {
                let Some(bs) = this.server_settings.as_mut().and_then(|s| s.bans.as_mut()).filter(|b| !b.banning) else {
                    return;
                };
                if let Ok(seconds) = value.parse() {
                    bs.duration = seconds;
                    cx.notify();
                }
            });
        });
        let chosen = bs.duration_seconds(cx);
        let label = |key| div()
            .text_size(px(14.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_secondary())
            .child(tr(key));
        let view = cx.entity();
        let mut select = crate::ui::Select::new("ss-ban-delete", Some(SharedString::from(bs.delete_seconds.to_string())))
            .popup_bounds(deletion_bounds.clone())
            .disabled(bs.banning)
            .full_width()
            .compact(true);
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
                        bs.delete_seconds = seconds;
                        cx.notify();
                    }
                }
            })
        });
        Some(
            crate::ui::popover(at)
                .width(px(352.0_f32.min((self.viewport_w - 24.).max(240.))))
                .on_dismiss(move |window, cx| {
                    if [duration_bounds.get(), deletion_bounds.get()].into_iter().flatten()
                        .any(|bounds| bounds.contains(&window.mouse_position()))
                    {
                        return;
                    }
                    close.update(cx, |this, cx| {
                        this.ss_bans_close_overlay(cx);
                    })
                })
                .child(
                    div().id("ss-ban-form").debug_selector(|| "ss-ban-form".into())
                        .max_h(px((self.viewport_h - 20.0).max(220.0)))
                        .overflow_y_scroll()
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
                        .child(Field::new("ss-ban-user", &bs.ban_input).box_height(40.0))
                        .child(Field::new("ss-ban-reason", &bs.reason).box_height(40.0))
                        .child(label("moderation.banDuration"))
                        .child(div().w_full().debug_selector(|| "ss-ban-duration".into()).child(duration))
                        .when(bs.duration == CUSTOM, |form| {
                            let mut row = div().flex().gap(px(8.0));
                            for ((id, key), field) in [
                                ("ss-ban-days", "moderation.dayLabel"),
                                ("ss-ban-hours", "moderation.hourLabel"),
                                ("ss-ban-minutes", "moderation.minuteLabel"),
                            ].into_iter().zip(&bs.custom) {
                                row = row.child(
                                    div().min_w_0().flex_1().flex().flex_col().gap(px(4.0))
                                        .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(tr(key)))
                                        .child(div().w_full().debug_selector(|| id.into()).child(Field::new(id, field).box_height(32.0)))
                                );
                            }
                            form.child(row).when(chosen.is_none(), |form| {
                                form.child(div().text_size(px(12.0)).text_color(Theme::text_muted())
                                    .debug_selector(|| "ss-ban-invalid-duration".into())
                                    .child(tr("moderation.selectValidDuration")))
                            })
                        })
                        .child(label("moderation.deleteBanMessages"))
                        .child(div().w_full().debug_selector(|| "ss-ban-delete".into()).child(select))
                        .when(bs.delete_seconds != 0, |d| {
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
                                    || ban_payload(bs.ban_input.read(cx).text(), bs.reason.read(cx).text(), bs.delete_seconds, chosen)
                                        .is_none(),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.ss_bans_commit(cx)))
                            .into_div().debug_selector(|| "ss-ban-confirm".into()),
                        ),
                )
                .into_any_element(),
        )
    }
}

// Keep the member, reason and deadline columns aligned with BanRows.tsx.
fn ban_cell(cell: gpui::Div, weight: f32) -> gpui::Div {
    let mut cell = cell.flex_1().min_w_0();
    cell.style().flex_grow = Some(weight);
    cell
}

fn subtitle(key: &'static str) -> gpui::Div {
    note(tr(key)).text_size(px(12.)).text_color(Theme::text_tertiary()).font(crate::theme::inter(FontWeight::SEMIBOLD))
}

fn ban_penalty(member: &BannedMember) -> gpui::Div {
    let reason = member.banned_reason.as_deref().filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| tr("serverSettings.bans.noReason"));
    let moderator = member.banned_by_user.as_ref().map(|u| user_name(Some(u), member.banned_by)).unwrap_or_else(|| {
        if member.banned_by > 0 { format!("#{}", member.banned_by) } else { tr("serverSettings.bans.unknownUser").to_owned() }
    });
    let label = crate::guild_admin_tools::ban_timestamp(&member.banned_at)
        .map_or_else(|| moderator.clone(), |time| format!("{moderator} · {time}"));
    column().min_w_0().gap(px(2.))
        .child(note(reason.to_owned()).text_size(px(14.)).line_height(px(20.)))
        .child(div().flex().items_center().gap(px(4.))
            .child(icon("icons/solar-shield-user-bold-duotone.svg", 14., Theme::text_tertiary()))
            .child(note(label).flex_1().min_w_0().text_size(px(12.)).text_color(Theme::text_tertiary())))
}

#[cfg(test)]
mod ban_duration_tests {
    use super::*;

    #[test]
    fn deletion_window_is_independent_of_ban_length() {
        for seconds in [0, 3600, 86400, 604800, 2592000] {
            let start = chrono::Utc::now();
            let request = ban_payload(" alice ", "", -1, ban_seconds(seconds, ["", "", ""])).unwrap();
            assert_eq!(request.username.as_deref(), Some("alice"));
            assert_eq!(request.delete_message_seconds, Some(-1));
            if seconds == 0 {
                assert!(request.until.is_none());
            } else {
                let expiry = chrono::DateTime::parse_from_rfc3339(&request.until.unwrap()).unwrap();
                assert!((expiry.timestamp() - start.timestamp() - seconds).abs() <= 1);
            }
        }
    }

    #[test]
    fn custom_bans_validate_on_submit() {
        for invalid in [["", "", ""], ["0", "0", "0"], ["1", "24", ""], ["", "", "60"], ["-1", "", ""], ["+1", "", ""], ["3000000", "", ""]] {
            assert!(ban_payload("42", "", 0, ban_seconds(CUSTOM, invalid)).is_none());
        }
        let custom = ban_seconds(CUSTOM, ["2", "1", "5"]);
        assert_eq!(custom, Some(176700));
        let request = ban_payload("42", " reason ", 3600, custom).unwrap();
        assert_eq!(request.user_id, Some(42));
        assert_eq!(request.reason.as_deref(), Some("reason"));
        assert_eq!(request.delete_message_seconds, Some(3600));
        assert!(request.until.is_some());
    }
}
