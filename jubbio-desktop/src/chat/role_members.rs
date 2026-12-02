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
                div().id(("chat-role-user", index)).w_full().flex().items_center().gap(px(12.0)).p(px(8.0))
                    .cursor_pointer().hover(|row| row.bg(Theme::interactive_hover())).child(picture)
                    .child(div().flex().flex_col().child(crate::name_style::name(id, name))
                        .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(member.username)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let own = this.data().is_some_and(|data| data.me.id == id);
                        this.close_chat_role_members(cx);
                        this.open_profile_modal_for(id, false, own, cx);
                    })).into_any_element()
            })
        }).h(px(300.0));
        let ink = if state.color == 0 { Theme::accent_primary_text() } else { gpui::rgb(state.color) };
        Some(Dialog::new("chat-role-members").plain().max_width(440.0)
            .on_dismiss(move |_, cx| dismiss.update(cx, |this, cx| { this.close_chat_role_members(cx); }))
            .child(div().flex().items_center().gap(px(8.0)).p(px(16.0))
                .child(div().rounded(px(6.0)).px(px(8.0)).py(px(4.0)).font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink).bg(alpha(ink, 0.15)).child(format!("@{}", state.name)))
                .child(div().text_size(px(12.0)).text_color(Theme::text_muted())
                    .child(format!("{} {}", state.total, crate::i18n::tr("common.member")))))
            .child(div().relative().px(px(8.0))
                .when(state.rows.is_empty() && state.busy, |body| body.p(px(16.0)).child(crate::ui::spinner("role-members-loading", 24.0, Theme::text_muted())))
                .when(state.rows.is_empty() && !state.busy && !state.failed, |body| body.p(px(16.0)).child(tr("common.noResults")))
                .when(!state.rows.is_empty(), |body| body.child(member_list).child(crate::ui::scrollbar(
                    "chat-role-members-scroll", crate::ui::ScrollMetrics::from_list(&list_state), crate::ui::ScrollTarget::List(list_state),
                ))))
            .when(state.failed || state.busy && !state.rows.is_empty(), |dialog| {
                dialog.child(div().p(px(12.0)).child(Btn::new("chat-role-members-more",
                    tr(if state.failed { "common.retry" } else { "common.loading" }))
                    .kind(BtnKind::Secondary).loading(state.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.load_chat_role_members(cx)))))
            })
            .into_any_element())
    }
}
