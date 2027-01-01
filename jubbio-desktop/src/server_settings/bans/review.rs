//! The appeal panel lives in the same directory as the banned members.
//! Replies are keyed by appeal ID so a search, tab switch or retry does not discard them.
use super::*;
use super::directory::{Pending, Reviews};
use crate::guild_admin_tools::{button, column, field, note, row};
use crate::i18n::tr;
use crate::navigation::next_request_epoch;
use reqwest::Method;
use serde_json::Value;

#[derive(Clone)]
pub(super) struct Review {
    pub item: Pending,
    field: Entity<TextInput>,
    pub(super) expanded: bool,
    failed: bool,
    writing: Option<u64>,
}

#[derive(Default)]
pub(super) struct Queue {
    pub rows: Vec<Review>,
    pub loading: bool,
    pub failed: bool,
    pub more: bool,
    request: u64,
}

impl Queue {
    pub fn busy(&self) -> bool { self.loading || self.rows.iter().any(|r| r.writing.is_some()) }

    pub fn interrupt(&mut self) {
        self.request = next_request_epoch();
        self.loading = false;
        self.failed = true;
    }

    pub fn refresh(&mut self, items: Vec<Pending>, more: bool, cx: &mut Context<HomeView>) {
        let mut previous: HashMap<_,_> = std::mem::take(&mut self.rows).into_iter()
            .map(|old| (old.item.id.clone(), old)).collect();
        self.more = more;
        self.failed = false;
        self.loading = false;
        self.rows = items.into_iter().enumerate().map(|(index, item)| {
            if let Some(mut old) = previous.remove(&item.id).filter(|old| {
                old.item.guild_id == item.guild_id && old.item.user_id == item.user_id
            }) {
                old.item = item;
                return old;
            }
            let field = cx.new(|cx| TextInput::new("", false, cx)
                .with_multiline().with_box_height(48.).with_max_len(500));
            cx.subscribe(&field, |_, _, _: &Edited, cx| cx.notify()).detach();
            Review { item, field, expanded: index == 0, failed: false, writing: None }
        }).collect();
    }
}

impl HomeView {
    pub(super) fn ss_bans_reviews_load(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.data().map(|d| d.me.id).filter(|n| *n > 0) else { return };
        let Some(settings) = self.server_settings.as_mut() else { return };
        let (guild, instance) = (settings.guild_id.clone(), settings.instance);
        let Some(queue) = settings.bans.as_mut().map(|b| &mut b.queue) else { return };
        let request = next_request_epoch();
        queue.request = request;
        queue.failed = false;
        queue.loading = true;
        let path = format!("/api/v1/guilds/{guild}/appeals");
        self.run_in_background(
            move |api| api.silent_json::<Reviews>(Method::GET, &path, None),
            move |this, result, cx| {
                if this.data().is_none_or(|d| d.me.id != account) { return; }
                let Some(queue) = this.server_settings.as_mut().filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.bans.as_mut()).map(|b| &mut b.queue).filter(|q| q.request == request) else { return };
                queue.loading = false;
                match result {
                    Ok(data) => {
                        let more = data.has_more;
                        queue.refresh(data.current(&guild, account), more, cx);
                    }
                    Err(_) => queue.failed = true,
                }
                cx.notify();
            }, cx,
        );
    }

    fn ss_review_appeal(&mut self, id: &str, decision: &'static str, cx: &mut Context<Self>) {
        let Some(account) = self.data().map(|d| d.me.id) else { return };
        let Some(settings) = self.server_settings.as_ref().filter(|s| s.active == "bans") else { return };
        let (guild, instance) = (settings.guild_id.clone(), settings.instance);
        if !self.tools_online() || !self.resolved_guild_access(&guild).has(1 << 2) { return; }
        let Some(queue) = self.server_settings.as_mut().and_then(|s| s.bans.as_mut())
            .filter(|b| b.reviewing && !b.queue.loading && !b.queue.failed).map(|b| &mut b.queue) else { return };
        let Some(entry) = queue.rows.iter_mut().find(|r| r.item.id == id && r.expanded && r.writing.is_none()) else { return };
        if !entry.item.eligible(&guild, account) { return; }
        let Some(body) = Self::appeal_reply_body(entry.item.active, &entry.item.decision, decision, entry.field.read(cx).text()) else { return };
        let request = next_request_epoch();
        entry.writing = Some(request);
        entry.failed = false;
        let id = id.to_owned();
        let path = format!("/api/v1/guilds/{guild}/appeals/{id}");
        cx.notify();
        self.run_in_background(
            move |api| api.silent_json::<Value>(Method::PUT, &path, Some(&body)),
            move |this, result, cx| {
                let Some(queue) = this.server_settings.as_mut().filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.bans.as_mut()).map(|b| &mut b.queue) else { return };
                let Some(entry) = queue.rows.iter_mut().find(|r| r.item.id == id && r.writing == Some(request)) else { return };
                entry.writing = None;
                let conflict = result.as_ref().is_err_and(|err| err.status == Some(409));
                if result.is_ok() || conflict {
                    queue.rows.retain(|r| r.item.id != id);
                    if result.is_ok() {
                        this.toast(crate::auth::ToastKind::Success, tr("guildTools.saved"), "", cx);
                    } else {
                        this.toast(crate::auth::ToastKind::Error, tr("server.operationFailed"), "", cx);
                    }
                    this.ss_bans_load(cx);
                } else {
                    entry.failed = true;
                }
                cx.notify();
            }, cx,
        );
    }

    pub(super) fn ss_appeal_card(&mut self, review: Review, member: Option<&BannedMember>, busy: bool, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let item = &review.item;
        let id = item.id.clone();
        let open = review.expanded;
        let disabled = busy || review.writing.is_some();
        let stacked = width > 0. && width < 480.;
        let narrow = width > 0. && width < 384.;
        let time = item.created_at.as_deref().and_then(crate::guild_admin_tools::ban_timestamp)
            .map(|time| row().gap(px(6.)).when(stacked, |line| line.w_full())
                .child(icon("icons/solar-clock-circle-linear.svg", 16., Theme::text_tertiary()))
                .child(note(time).text_size(px(12.)).text_color(Theme::text_tertiary())));
        let label = tr(if open { "common.close" } else { "serverSettings.bans.review" });
        let toggle = button(format!("ss-review-toggle-{id}"), if open { "" } else { label }, false,
            move |this, cx| {
                if let Some(r) = this.server_settings.as_mut().and_then(|s| s.bans.as_mut())
                    .and_then(|b| b.queue.rows.iter_mut().find(|r| r.item.id == id)) {
                    r.expanded = !r.expanded;
                    cx.notify();
                }
            }, cx)
            .variant(ButtonVariant::Ghost).flat()
            .icon_right(if open { "icons/lucide-chevron-up.svg" } else { "icons/lucide-chevron-down.svg" })
            .into_div().gap(px(if open { 0. } else { 6. }))
            .text_size(px(12.)).rounded(px(8.)).bg(alpha(Theme::surface_inset(), 0.6))
            .simple_tooltip(format!("ss-review-toggle-tip-{}", item.id), label)
            .debug_selector(|| format!("ss-review-toggle-{}", item.id));
        let mut head = row().w_full().gap(px(12.)).p(px(16.))
            .child(self.ss_ban_identity(item.user_id, member.and_then(|m| m.user.as_ref()), cx));
        head = if stacked { head.child(toggle).children(time) } else { head.children(time).child(toggle) };
        let card = div().debug_selector(|| format!("ss-review-card-{}", item.id))
            .w_full().min_w_0().rounded(px(16.)).border_1().border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.6)).child(head);
        if !open {
            return card.child(note(item.reason.clone()).px(px(16.)).pb(px(16.)).text_size(px(14.))
                .max_h(px(56.)).overflow_hidden()).into_any_element();
        }
        let mut body = column().min_w_0().px(px(16.)).pb(px(16.));
        if let Some(member) = member {
            body = body.child(div().w_full().min_w_0().flex().gap(px(20.)).px(px(14.)).py(px(12.)).rounded(px(12.))
                .when(stacked, |d| d.flex_col().gap(px(12.)))
                .bg(alpha(Theme::surface_overlay(), 0.7))
                .child(column().min_w_0().gap(px(6.)).when(!stacked, |d| d.flex_1())
                    .child(subtitle("serverSettings.bans.banReasonHeader")).child(ban_penalty(member)))
                // `minmax(9rem,auto)`: as wide as its longest line. Without `nowrap` the auto-sized cell is measured
                // at zero width first and the date breaks after every letter.
                .child(div().flex().flex_col().flex_none().whitespace_nowrap().gap(px(6.)).min_w(px(144.))
                    .when(!stacked, |d| d.border_l_1().border_color(Theme::border_default()).pl(px(20.)))
                    .child(subtitle("guildTools.banEnd"))
                    .child(crate::guild_admin_tools::ban_deadline(member.banned_until.as_deref()))));
        }
        let length = review.field.read(cx).text().encode_utf16().count();
        let disabled = disabled || length > 500;
        let mut buttons = row().justify_end().mt(px(4.)).when(narrow, |d| d.w_full().flex_col());
        for (decision, label, symbol) in [
            ("rejected", "guildTools.reject", "icons/solar-forbidden-bold-duotone.svg"),
            ("accepted", "guildTools.accept", "icons/solar-shield-check-bold-duotone.svg"),
        ] {
            let id = item.id.clone();
            buttons = buttons.child(crate::guild_admin_tools::guild_action(
                format!("ss-review-{decision}-{id}"), tr(label), symbol, decision == "rejected", disabled,
                move |this, _, _, cx| this.ss_review_appeal(&id, decision, cx), cx,
            ).when(narrow, |b| b.w_full()));
        }
        card.child(body
            .child(column().gap(px(6.)).mt(px(4.))
                .child(note(tr("serverSettings.bans.appealMessage")).text_size(px(14.))
                    .font(crate::theme::inter(FontWeight::MEDIUM)))
                .child(note(item.reason.clone()).text_size(px(14.)).line_height(px(22.)).text_color(Theme::text_primary())))
            .child(row().justify_between()
                .child(note(tr("serverSettings.bans.appealReply")).text_size(px(14.))
                    .font(crate::theme::inter(FontWeight::MEDIUM)))
                .child(note(format!("{length}/500")).text_size(px(12.))
                    .text_color(if length > 500 { Theme::status_error() } else { Theme::text_muted() })))
            .child(field(&review.field).debug_selector(|| format!("ss-review-input-{}", item.id))
                .bg(alpha(Theme::surface_base(), 0.6)).py(px(6.))
                .border_1().border_color(Theme::border_default()))
            .when(review.failed, |d| d.child(note(tr("server.operationFailed"))
                .debug_selector(|| format!("ss-review-error-{}", item.id)).text_color(Theme::status_error())))
            .when(review.writing.is_some(), |d| d.child(note(tr("common.loading"))))
            .child(buttons)).into_any_element()
    }
}

#[cfg(test)]
#[gpui::test]
fn appeal_refresh_preserves_only_the_same_recipients_reply(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
        let view = cx.new(|cx| HomeView::create(cx, false));
        view.update(cx, |_, cx| {
            let mut queue = Queue::default();
            let request = |id: &str, user_id| Pending {
                id: id.into(), guild_id: "629".into(), user_id, active: true,
                decision: "pending".into(), reason: "review".into(), created_at: None, ban: None,
            };
            queue.refresh(vec![request("11", 1), request("12", 2)], false, cx);
            let field = queue.rows[0].field.clone();
            field.update(cx, |f, cx| f.set_text("unsent", cx));
            queue.loading = true;
            queue.interrupt();
            assert!(!queue.busy() && queue.failed);
            queue.refresh(vec![request("12", 2), request("11", 1)], false, cx);
            assert!(!queue.failed);
            assert_eq!(queue.rows[1].field.entity_id(), field.entity_id());
            assert_eq!(queue.rows[1].field.read(cx).text(), "unsent");
            assert!(queue.rows[1].expanded);
            queue.refresh(vec![request("11", 3)], false, cx);
            assert_ne!(queue.rows[0].field.entity_id(), field.entity_id());
            assert!(queue.rows[0].field.read(cx).text().is_empty());
        });
    });
}
