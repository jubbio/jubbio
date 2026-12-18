use crate::{home::HomeView, i18n::tr, rest::guilds::RoleMember, theme::{alpha, Theme}, ui::{Btn, BtnKind, Dialog}};
use gpui::{div, list, prelude::*, px, AnyElement, Context, FontWeight, ListAlignment, ListState};

pub(super) struct RoleMembers {
    guild: String,
    role: String,
    name: String,
    color: u32,
    request: u64,
    rows: Vec<RoleMember>,
    page: i64,
    total: i64,
    more: bool,
    busy: bool,
    failed: bool,
    list: ListState,
}

impl HomeView {
    pub(super) fn open_chat_role_members(&mut self, role: String, name: String, color: u32, cx: &mut Context<Self>) {
        let Some((Some(guild), _)) = self.open_scope() else { return };
        self.message_ui.role_members = Some(RoleMembers {
            guild, role, name, color, request: crate::navigation::next_request_epoch(),
            rows: Vec::new(), page: 0, total: 0, more: true, busy: false, failed: false,
            list: ListState::new(0, ListAlignment::Top, px(200.0)),
        });
        self.load_chat_role_members(cx);
    }

    pub(super) fn close_chat_role_members(&mut self, cx: &mut Context<Self>) -> bool {
        let closed = self.message_ui.role_members.take().is_some();
        if closed { cx.notify(); }
        closed
    }

    fn load_chat_role_members(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.message_ui.role_members.as_mut().filter(|state| !state.busy && state.more) else { return };
        state.busy = true;
        state.failed = false;
        let (guild, role, request, page) = (state.guild.clone(), state.role.clone(), state.request, state.page + 1);
        let generation = self.realtime.generation;
        self.run_in_background(
            move |api| crate::rest::guilds::get_members_by_role(&api, &guild, &role, Some(page), Some(50)),
            move |this, result, cx| {
                if this.realtime.generation != generation { return; }
                let Some(state) = this.message_ui.role_members.as_mut().filter(|state| state.request == request) else { return };
                state.busy = false;
                match result {
                    Ok(result) => {
                        let old = state.rows.len();
                        for member in result.data {
                            if !state.rows.iter().any(|old| old.user_id == member.user_id) { state.rows.push(member); }
                        }
                        state.list.splice(old..old, state.rows.len() - old);
                        state.page = page;
                        state.total = result.total;
                        state.more = result.has_next;
                    }
                    Err(_) => state.failed = true,
                }
                cx.notify();
            }, cx,
        );
        cx.notify();
    }

    pub(super) fn chat_role_members_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.message_ui.role_members.as_ref()?;
        if self.open_scope().and_then(|(guild, _)| guild).as_deref() != Some(&state.guild) { return None; }
        let owner = cx.entity();
        let dismiss = owner.clone();
        let list_state = state.list.clone();
        let request = state.request;
        let owner_weak = cx.weak_entity();
        let count = state.rows.len();
        list_state.set_scroll_handler(move |event, _, cx| {
            if event.visible_range.end.saturating_add(10) < count { return; }
            let owner = owner_weak.clone();
            cx.defer(move |cx| {
                let _ = owner.update(cx, |this, cx| {
                    if this.message_ui.role_members.as_ref().is_some_and(|state| state.request == request && !state.failed) {
                        this.load_chat_role_members(cx);
                    }
                });
            });
        });
        let member_list = list(list_state.clone(), move |index, _, cx| {
            owner.update(cx, |this, cx| {
                let Some(member) = this.message_ui.role_members.as_ref().filter(|state| state.request == request)
                    .and_then(|state| state.rows.get(index)).cloned() else { return div().into_any_element() };
                let id = member.user_id;
                let name = member.display_name.filter(|name| !name.is_empty()).unwrap_or_else(|| member.username.clone());
                let picture = this.avatar(member.avatar_url.as_deref(), &name, 40.0, 15.0, cx);
                let owner_crown = member.is_owner.then(|| crate::ui::icon("icons/solar-crown-bold-duotone.svg", 16.0, crate::theme::tw::yellow_500()));
                div().id(("chat-role-user", index)).w_full().flex().items_center().gap(px(12.0)).px(px(16.0)).py(px(10.0))
                    .cursor_pointer().hover(|row| row.bg(Theme::interactive_muted())).child(picture)
                    .child(div().flex_1().min_w_0().flex().flex_col()
                        .child(div().truncate().text_size(px(14.0)).line_height(px(20.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_secondary())
                            .child(crate::name_style::name(id, name)))
                        .child(div().truncate().text_size(px(12.0)).text_color(Theme::text_muted()).child(format!("@{}", member.username))))
                    .children(owner_crown)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let own = this.data().is_some_and(|data| data.me.id == id);
                        this.close_chat_role_members(cx);
                        this.open_profile_modal_for(id, false, own, cx);
                    }))
                    .into_any_element()
            })
        }).h(px(320.0));
        // React `RoleMembersDialog`: the header is tinted with the role colour (15 %), a dot and `@role` in that colour,
        // the member count under it, a divider, then the 320px member list.
        let radius = jubbio_ui::dialog::RADIUS;
        let ink = if state.color == 0 { Theme::text_secondary() } else { gpui::rgb(state.color) };
        let header_fill = if state.color == 0 { gpui::Rgba { a: 0.0, ..ink } } else { alpha(ink, 0.15) };
        let skeleton = || div().w_full().flex().items_center().gap(px(12.0)).px(px(16.0)).py(px(10.0))
            .child(div().size(px(40.0)).flex_none().rounded_full().bg(alpha(Theme::surface_inset(), 0.4)))
            .child(div().flex().flex_col().gap(px(6.0))
                .child(div().h(px(14.0)).w(px(112.0)).rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.4)))
                .child(div().h(px(10.0)).w(px(80.0)).rounded(px(4.0)).bg(alpha(Theme::surface_inset(), 0.4))));
        let body = div().relative().h(px(320.0)).w_full()
            .when(state.rows.is_empty() && state.busy, |body| body.p(px(8.0)).flex().flex_col().children((0..6).map(|_| skeleton())))
            .when(state.rows.is_empty() && !state.busy, |body| body.flex().items_center().justify_center()
                .text_size(px(14.0)).text_color(Theme::text_muted()).child(tr(if state.failed { "common.retry" } else { "common.noResults" })))
            .when(!state.rows.is_empty(), |body| body.child(member_list).child(crate::ui::scrollbar(
                "chat-role-members-scroll", crate::ui::ScrollMetrics::from_list(&list_state), crate::ui::ScrollTarget::List(list_state),
            )));
        Some(Dialog::new("chat-role-members").max_width(448.0)
            .on_dismiss(move |_, cx| dismiss.update(cx, |this, cx| { this.close_chat_role_members(cx); }))
            .child(div().w_full().flex().items_center().gap(px(12.0)).px(px(16.0)).pr(px(56.0)).py(px(12.0))
                .rounded_t(px(radius)).bg(header_fill)
                .border_b_1().border_color(Theme::border_subtle())
                .child(div().flex_1().min_w_0().flex().flex_col()
                    .child(div().truncate().text_size(px(14.0)).line_height(px(20.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(ink)
                        .child(format!("@{}", state.name)))
                    .child(div().text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_muted())
                        .child(format!("{} {}", state.total, crate::i18n::tr("common.member"))))))
            .child(body)
            .when(state.busy && !state.rows.is_empty(), |dialog| {
                dialog.child(div().py(px(8.0)).flex().justify_center().border_t_1().border_color(Theme::border_subtle())
                    .text_size(px(12.0)).text_color(Theme::text_muted()).child(tr("common.loading")))
            })
            .when(state.failed && !state.rows.is_empty(), |dialog| {
                dialog.child(div().p(px(12.0)).child(Btn::new("chat-role-members-more", tr("common.retry"))
                    .kind(BtnKind::Secondary)
                    .on_click(cx.listener(|this, _, _, cx| this.load_chat_role_members(cx)))))
            })
            .into_any_element())
    }
}
