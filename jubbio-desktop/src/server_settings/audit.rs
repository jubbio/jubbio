//! Read-only server audit trail, matching AuditLogSettings.tsx filters and 50-entry pages.
use super::*;
use crate::rest::audit_log::{AuditLogEntry, AuditLogListParams};
use std::collections::HashSet;

pub struct AuditState {
    rows: Vec<AuditLogEntry>,
    loading: bool,
    loading_more: bool,
    error: Option<String>,
    request: u64,
    offset: i64,
    more: bool,
    action: String,
    target: String,
    filter: Option<(bool, gpui::Point<gpui::Pixels>)>,
    search: Entity<TextInput>,
    expanded: HashSet<String>,
    /// Virtualized list of the flattened day headers / cards; `list_key` tells when its contents changed.
    list: gpui::ListState,
    list_key: (usize, String),
}

impl HomeView {
    pub(crate) fn bench_audit_filter(&mut self, action: bool, cx: &mut Context<Self>) {
        self.server_settings.as_mut().unwrap().audit.as_mut().unwrap()
            .open_filter(action, gpui::point(px(520.), px(300.)), cx);
    }

    pub(super) fn ss_audit_fixture(&mut self, cx: &mut Context<Self>) {
        self.ss_audit_ensure(cx);
        let a = self.server_settings.as_mut().unwrap().audit.as_mut().unwrap();
        a.request = crate::navigation::next_request_epoch();
        a.loading = false;
        a.more = false;
        a.rows = serde_json::from_value(serde_json::json!([
            {"id":"audit-example-one","actor":{"id":1,"username":"Moderatör"},"target_type":"role","target_id":"qa-role","action":"role_update","changes":{"before":{"name":"Üye","permissions":1024,"color":0},"after":{"name":"Topluluk","permissions":3072,"color":3788799}},"created_at":"2026-11-25T12:30:00Z"},
            {"id":"audit-example-two","actor":{"id":1,"username":"Moderatör"},"target_type":"channel","target_id":"qa-channel","action":"channel_create","changes":{"name":"duyurular","is_private":false},"created_at":"2026-11-25T12:20:00Z"}
        ])).unwrap();
    }
    pub(super) fn ss_audit_ensure(&mut self, cx: &mut Context<Self>) {
        if self.server_settings.as_ref().is_none_or(|s| s.audit.is_some()) {
            return;
        }
        let search = cx.new(|cx| TextInput::new(crate::i18n::tr("common.search"), false, cx));
        cx.subscribe(&search, |_, _, _: &Edited, cx| cx.notify()).detach();
        self.server_settings.as_mut().unwrap().audit = Some(AuditState {
            rows: Vec::new(),
            loading: true,
            loading_more: false,
            error: None,
            request: 0,
            offset: 0,
            more: false,
            action: "all".into(),
            target: "all".into(),
            filter: None,
            search,
            expanded: HashSet::new(),
            list: gpui::ListState::new(0, gpui::ListAlignment::Top, gpui::px(400.0)),
            list_key: (0, String::new()),
        });
        self.ss_audit_load(true, cx);
    }

    pub(super) fn ss_audit_load(&mut self, reset: bool, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(1 << 7) {
            return;
        }
        let Some(a) = self.server_settings.as_mut().and_then(|s| s.audit.as_mut()) else {
            return;
        };
        if !reset && (a.loading || a.loading_more || !a.more) {
            return;
        }
        a.request = crate::navigation::next_request_epoch();
        let request = a.request;
        a.loading = reset;
        a.loading_more = !reset;
        a.error = None;
        let offset = if reset { 0 } else { a.offset };
        let params = AuditLogListParams {
            limit: Some(50),
            offset: Some(offset),
            action: if a.action == "all" {
                None
            } else {
                serde_json::from_value(serde_json::Value::String(a.action.clone())).ok()
            },
            target_type: if a.target == "all" {
                None
            } else {
                serde_json::from_value(serde_json::Value::String(a.target.clone())).ok()
            },
            actor_id: None,
        };
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::audit_log::get_audit_logs(&api, &target, Some(&params)),
            move |this, result, cx| {
                let Some(a) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.audit.as_mut())
                    .filter(|a| a.request == request)
                else {
                    return;
                };
                a.loading = false;
                a.loading_more = false;
                match result {
                    Ok(response) => {
                        a.more = response.audit_logs.len() == 50;
                        a.offset = offset + 50;
                        if reset {
                            a.rows = response.audit_logs;
                            a.expanded.clear();
                        } else {
                            for row in response.audit_logs {
                                if !a.rows.iter().any(|r| r.id == row.id) {
                                    a.rows.push(row);
                                }
                            }
                        }
                    }
                    Err(error) => a.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn ss_audit_close_filter(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(a) = self.server_settings.as_mut().and_then(|s| s.audit.as_mut()) {
            if a.filter.take().is_some() {
                a.search.update(cx, |i, cx| i.set_text("", cx));
                cx.notify();
                return true;
            }
        }
        false
    }


    /// The filters changed or refresh: the first page again.
    pub(super) fn ss_audit_reload(&mut self, cx: &mut Context<Self>) {
        self.ss_audit_load(true, cx);
    }

    /// "Load more": the next page.
    pub(super) fn ss_audit_more(&mut self, cx: &mut Context<Self>) {
        self.ss_audit_load(false, cx);
    }
}

impl AuditState {
    pub(super) fn rows(&self) -> &[AuditLogEntry] {
        &self.rows
    }
    pub(super) fn action(&self) -> &str {
        &self.action
    }
    pub(super) fn target(&self) -> &str {
        &self.target
    }
    pub(super) fn is_loading(&self) -> bool {
        self.loading
    }
    pub(super) fn is_loading_more(&self) -> bool {
        self.loading_more
    }
    pub(super) fn has_more(&self) -> bool {
        self.more
    }
    pub(super) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub(super) fn expanded_ids(&self) -> HashSet<String> {
        self.expanded.clone()
    }
    /// Brings the list in line with `count` flattened items; appended pages keep the scroll position.
    pub(super) fn sync_list(&mut self, count: usize, key: (usize, String)) -> gpui::ListState {
        if self.list_key != key || self.list.item_count() != count {
            let appended = self.list_key.1 == key.1 && key.0 >= self.list_key.0;
            let top = self.list.logical_scroll_top();
            self.list.reset(count);
            if appended {
                self.list.scroll_to(top);
            }
            self.list_key = key;
        }
        self.list.clone()
    }
    pub(super) fn toggle(&mut self, id: &str) {
        if !self.expanded.remove(id) {
            self.expanded.insert(id.to_owned());
        }
    }
    pub(super) fn filter(&self) -> Option<(bool, gpui::Point<gpui::Pixels>)> {
        self.filter
    }
    pub(super) fn open_filter(&mut self, is_action: bool, at: gpui::Point<gpui::Pixels>, cx: &mut Context<HomeView>) {
        self.filter = Some((is_action, at));
        self.search.update(cx, |input, cx| input.set_text("", cx));
    }
    pub(super) fn focus_search(&self, window: &mut Window, cx: &mut Context<HomeView>) {
        self.search.read(cx).focus(window);
    }
    pub(super) fn search_text(&self, cx: &Context<HomeView>) -> String {
        self.search.read(cx).text().to_owned()
    }
    pub(super) fn search_entity(&self) -> Entity<TextInput> {
        self.search.clone()
    }
    /// Picks a filter value and closes the popover.
    pub(super) fn choose(&mut self, is_action: bool, value: &str) {
        if is_action {
            self.action = value.into();
        } else {
            self.target = value.into();
        }
        self.filter = None;
    }
}

/// The operation badge of an entry.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Op {
    Create,
    Update,
    Delete,
    Add,
    Remove,
    Special,
}

/// `getActionMeta`: the category of an action, its operation and an own glyph for some member actions.
pub(super) struct Meta {
    pub category: &'static str,
    pub op: Op,
    pub special: Option<&'static str>,
}

pub(super) fn meta(action: &str) -> Meta {
    use Op::*;
    let m = |category, op| Meta { category, op, special: None };
    let s = |category, op, glyph| Meta { category, op, special: Some(glyph) };
    match action {
        "guild_create" => m("guild", Create),
        "guild_update" => m("guild", Update),
        "guild_delete" => m("guild", Delete),
        "ownership_transfer" => m("ownership", Special),
        "member_kick" => s("member", Remove, "icons/solar-user-minus-bold-duotone.svg"),
        "member_ban" => s("member", Delete, "icons/solar-forbidden-bold-duotone.svg"),
        "member_unban" => s("member", Create, "icons/solar-shield-cross-bold-duotone.svg"),
        "member_timeout" => s("member", Update, "icons/solar-clock-circle-bold-duotone.svg"),
        "member_timeout_clear" => s("member", Create, "icons/solar-clock-circle-bold-duotone.svg"),
        "member_bulk_kick" => s("member", Delete, "icons/solar-user-minus-bold-duotone.svg"),
        "role_create" => m("role", Create),
        "role_update" | "role_reorder" => m("role", Update),
        "role_delete" => m("role", Delete),
        "role_assign" | "role_bulk_assign" => m("role", Add),
        "role_remove" | "role_bulk_remove" => m("role", Remove),
        "channel_create" => m("channel", Create),
        "channel_update" | "channel_position_update" | "channel_position_bulk" => m("channel", Update),
        "channel_delete" => m("channel", Delete),
        "forum_post_archive" | "forum_post_unarchive" | "forum_post_status" => m("forum_post", Update),
        "forum_post_pin" | "forum_post_lock" => m("forum_post", Special),
        "forum_tag_create" => m("forum_post", Create),
        "forum_tag_update" | "forum_settings_update" => m("forum_post", Update),
        "forum_tag_delete" => m("forum_post", Delete),
        "category_create" => m("category", Create),
        "category_update" | "category_position_update" | "category_position_bulk" => m("category", Update),
        "category_delete" => m("category", Delete),
        "permission_overwrite_create" => m("channel_permission", Create),
        "permission_overwrite_update" | "permission_overwrite_bulk" => m("channel_permission", Update),
        "permission_overwrite_delete" => m("channel_permission", Delete),
        "category_permission_create" => m("category_permission", Create),
        "category_permission_update" | "category_permission_bulk" => m("category_permission", Update),
        "category_permission_delete" => m("category_permission", Delete),
        "invite_create" => m("invite", Create),
        "invite_update" => m("invite", Update),
        "invite_delete" => m("invite", Delete),
        "webhook_create" => m("webhook", Create),
        "webhook_update" => m("webhook", Update),
        "webhook_delete" => m("webhook", Delete),
        "emoji_create" | "soundboard_create" => m("emoji", Create),
        "emoji_update" | "soundboard_update" => m("emoji", Update),
        "emoji_delete" | "soundboard_delete" => m("emoji", Delete),
        "application_question_create" => m("guild", Create),
        "application_question_update" | "onboarding_draft_save" | "onboarding_asset_upload" | "creator_settings_update" => {
            m("guild", Update)
        }
        "application_question_delete" => m("guild", Delete),
        "creator_go_live" | "creator_go_offline" => m("guild", Special),
        "permission_update" => m("permission", Update),
        _ => m("guild", Update),
    }
}

pub(super) fn date_key(value: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|d| crate::dates::date(&d.with_timezone(&chrono::Local), crate::dates::DateStyle::Short))
        .unwrap_or_else(|_| value.split('T').next().unwrap_or(value).to_owned())
}

/// The label of a date group: Bugün, Dün or the long date.
pub(super) fn day_label(day: &str) -> String {
    let today = chrono::Local::now().date_naive();
    if day == today.to_string() {
        crate::i18n::tr("auditLog.today").to_owned()
    } else if day == (today - chrono::Duration::days(1)).to_string() {
        crate::i18n::tr("auditLog.yesterday").to_owned()
    } else {
        let parts: Vec<u32> = day.split('-').filter_map(|p| p.parse().ok()).collect();
        match parts.as_slice() {
            [y, m, d] => crate::dates::long_label(crate::dates::Ymd { y: *y as i32, m: *m, d: *d }),
            _ => day.to_owned(),
        }
    }
}
