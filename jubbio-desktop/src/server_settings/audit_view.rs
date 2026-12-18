//! The audit log tab as `AuditLogSettings.tsx` draws it: the two searchable filters and the refresh button, the date
//! groups with their rules, single cards and grouped runs of the same actor and category, the expanded entry with
//! its target, ids, reason and a diff of the changes. Loading, paging and the filters' state are in `audit.rs`.
use super::audit::{AuditState, Meta, Op};
use super::*;
use crate::rest::audit_log::AuditLogEntry;
use crate::theme::tw;
use crate::ui::Button;
use gpui::Rgba;
use serde_json::Value;

/// The tinted tile of a category: the glyph colour and its subtle background.
fn category_tone(category: &str) -> (Rgba, Rgba) {
    let info = (Theme::status_info(), Theme::status_info_subtle());
    let success = (Theme::status_success(), Theme::status_success_subtle());
    let warning = (Theme::status_warning(), Theme::status_warning_subtle());
    let accent = (Theme::accent_primary_text(), Theme::accent_subtle());
    match category {
        "member" | "guild" | "invite" | "forum_post" => info,
        "channel" | "category" => success,
        "webhook" | "ownership" | "emoji" => warning,
        "role" | "permission" | "channel_permission" | "category_permission" => accent,
        _ => (Theme::text_tertiary(), alpha(Theme::surface_inset(), 0.5)),
    }
}

fn category_icon(category: &str) -> &'static str {
    match category {
        "member" => "icons/solar-users-group-rounded-bold-duotone.svg",
        "role" => "icons/solar-shield-bold-duotone.svg",
        "channel" => "icons/solar-hashtag-bold-duotone.svg",
        "forum_post" => "icons/solar-archive-bold.svg",
        "invite" => "icons/solar-link-bold-duotone.svg",
        "webhook" => "icons/solar-programming-bold-duotone.svg",
        "permission" => "icons/solar-key-bold-duotone.svg",
        "ownership" => "icons/solar-crown-bold-duotone.svg",
        "category" => "icons/solar-folder-bold-duotone.svg",
        "emoji" => "icons/solar-emoji-funny-circle-bold-duotone.svg",
        "channel_permission" | "category_permission" => "icons/solar-layers-bold-duotone.svg",
        _ => "icons/solar-global-bold-duotone.svg",
    }
}

/// The badge in the corner: its glyph, fill and glyph colour.
fn op_badge(op: Op) -> (&'static str, Rgba, Rgba) {
    let white = tw::white();
    match op {
        Op::Create | Op::Add => ("icons/lucide-plus.svg", alpha(Theme::status_success(), 0.9), white),
        Op::Update => ("icons/solar-pen-bold-duotone.svg", alpha(Theme::status_info(), 0.9), white),
        Op::Delete => ("icons/solar-trash-bin-trash-bold-duotone.svg", alpha(Theme::status_error(), 0.9), white),
        Op::Remove => ("icons/solar-user-minus-bold-duotone.svg", alpha(Theme::status_warning(), 0.9), white),
        Op::Special => ("icons/solar-crown-bold-duotone.svg", alpha(Theme::status_warning(), 0.9), Theme::surface_base()),
    }
}

/// `ActionIcon`: the category tile (40px) with the operation badge at its bottom right.
fn action_icon(meta: &Meta) -> AnyElement {
    let (ink, tile) = category_tone(meta.category);
    let glyph = meta.special.unwrap_or_else(|| category_icon(meta.category));
    let (badge_icon, badge_bg, badge_ink) = op_badge(meta.op);
    div()
        .relative()
        .size(px(40.0))
        .flex_none()
        .child(
            div()
                .size(px(40.0))
                .rounded(px(12.0))
                .bg(tile)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(glyph, 20.0, ink)),
        )
        .child(
            div()
                .absolute()
                .bottom(px(-2.0))
                .right(px(-2.0))
                .size(px(18.0))
                .rounded_full()
                .border_2()
                .border_color(Theme::surface_base())
                .bg(badge_bg)
                .flex()
                .items_center()
                .justify_center()
                .child(icon(badge_icon, 10.0, badge_ink)),
        )
        .into_any_element()
}

fn tr_key(prefix: &str, key: &str, fallback: &str) -> String {
    crate::i18n::lookup(&format!("{prefix}.{key}")).map(str::to_owned).unwrap_or_else(|| fallback.to_owned())
}

fn action_label(action: &str) -> String {
    tr_key("auditLog.actions", action, action)
}

fn change_label(key: &str) -> String {
    tr_key("auditLog.changeKeys", key, key)
}

/// The label of a permission in the audit log (`PERM_LABELS`).
fn perm_label(key: &str, bit: u64) -> String {
    let _ = bit;
    crate::server_settings_perms::find(key).map(crate::server_settings_perms::label).unwrap_or_else(|| key.to_owned())
}

fn permission_names(bits: u64) -> Vec<String> {
    crate::server_settings_perms::PERMS
        .iter()
        .filter(|p| bits & p.bit == p.bit)
        .map(|p| perm_label(p.key, p.bit))
        .collect()
}

fn is_permission_key(key: &str) -> bool {
    key == "permissions" || key.ends_with("_permissions") || key == "role_permissions"
}

fn target_name(entry: &AuditLogEntry) -> String {
    if entry.target_type == "forum_post" {
        if let Some(title) = entry.changes.as_ref().and_then(|c| c.get("post_title")).and_then(Value::as_str) {
            return title.to_owned();
        }
    }
    match &entry.target {
        Some(target) => target
            .username
            .clone()
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("#{}", target.id)),
        None => format!("#{}", entry.target_id),
    }
}

fn actor_name(entry: &AuditLogEntry) -> String {
    if entry.actor.id == 0 {
        crate::i18n::tr("auditLog.systemActor").to_owned()
    } else {
        entry.actor.username.clone()
    }
}

// ---- the changes -------------------------------------------------------------------------------------------------

/// `InfoRow`: label (w-24) and the value.
fn info_row(label: String, value: AnyElement, last: bool) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .py(px(6.0))
        .when(!last, |row| row.border_b_1().border_color(alpha(Theme::border_default(), 0.5)))
        .child(
            div()
                .w(px(96.0))
                .flex_none()
                .truncate()
                .text_color(Theme::text_muted())
                .child(SharedString::from(label)),
        )
        .child(div().min_w_0().text_color(Theme::text_secondary()).child(value))
        .into_any_element()
}

/// `DiffRow`: label, the old value struck through in red, an arrow and the new value in green.
fn diff_row(label: String, before: AnyElement, after: AnyElement, last: bool) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap(px(8.0))
        .py(px(6.0))
        .when(!last, |row| row.border_b_1().border_color(alpha(Theme::border_default(), 0.5)))
        .child(
            div()
                .w(px(96.0))
                .flex_none()
                .truncate()
                .text_color(Theme::text_muted())
                .child(SharedString::from(label)),
        )
        .child(div().max_w(relative_percent(0.4)).truncate().text_color(alpha(tw::red_400(), 0.8)).line_through().child(before))
        .child(div().flex_none().text_color(Theme::text_muted()).child(icon("icons/lucide-arrow-right.svg", 14.0, Theme::text_muted())))
        .child(div().max_w(relative_percent(0.4)).truncate().text_color(tw::green_400()).child(after))
        .into_any_element()
}

fn relative_percent(value: f32) -> gpui::Length {
    gpui::relative(value).into()
}

fn muted_dash() -> AnyElement {
    div().italic().text_color(Theme::text_muted()).child("—").into_any_element()
}

/// `renderValue`: dates, booleans, colours, permissions, objects.
fn render_value(key: &str, value: &Value) -> AnyElement {
    match value {
        Value::Null => muted_dash(),
        Value::Bool(flag) => icon(
            if *flag { "icons/solar-check-circle-bold-duotone.svg" } else { "icons/lucide-x.svg" },
            14.0,
            if *flag { tw::green_400() } else { tw::red_400() },
        )
        .into_any_element(),
        Value::String(text) if key.ends_with("_at") || key == "expires_at" || key == "duration_until" => {
            match chrono::DateTime::parse_from_rfc3339(text) {
                Ok(date) => {
                    use chrono::{Datelike, Timelike};
                    let local = date.with_timezone(&chrono::Local);
                    let ymd = crate::dates::Ymd { y: local.year(), m: local.month(), d: local.day() };
                    div()
                        .child(SharedString::from(format!(
                            "{} {:02}:{:02}",
                            crate::dates::label(ymd, crate::dates::DateStyle::Medium),
                            local.hour(),
                            local.minute()
                        )))
                        .into_any_element()
                }
                Err(_) => div().child(SharedString::from(text.clone())).into_any_element(),
            }
        }
        Value::Number(number) if (key == "color" || key.ends_with("_color")) => {
            let color = number.as_u64().unwrap_or(0) as u32;
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .size(px(12.0))
                        .rounded_full()
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(gpui::rgb(color)),
                )
                .child(div().font_family("Consolas").child(SharedString::from(format!("#{color:06x}"))))
                .into_any_element()
        }
        Value::Number(number) if key == "permissions" || key.ends_with("_permissions") => {
            let names = permission_names(number.as_u64().unwrap_or(0));
            if names.is_empty() {
                muted_dash()
            } else {
                div()
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(names.join(", ")))
                    .into_any_element()
            }
        }
        Value::String(text) => div().child(SharedString::from(text.clone())).into_any_element(),
        Value::Number(number) => div().child(SharedString::from(number.to_string())).into_any_element(),
        other => div().font_family("Consolas").child(SharedString::from(other.to_string())).into_any_element(),
    }
}

/// `ChangesDisplay`.
fn changes_display(entry: &AuditLogEntry) -> Option<AnyElement> {
    let tr = crate::i18n::tr;
    let changes = entry.changes.as_ref()?;
    let frame = || {
        div()
            .mt(px(6.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(alpha(Theme::border_default(), 0.5))
            .bg(alpha(Theme::surface_inset(), 0.2))
            .px(px(12.0))
            .py(px(4.0))
            .text_size(px(11.0))
            .line_height(px(16.5))
            .flex()
            .flex_col()
    };
    let action = entry.action.as_str();
    if action == "forum_post_archive" || action == "forum_post_unarchive" {
        let keys: Vec<&str> = ["post_title", "post_id", "forum_channel_id", "thread_channel_id", "archive_trigger"]
            .into_iter()
            .filter(|key| changes.get(*key).is_some_and(|v| !v.is_null()))
            .collect();
        let mut table = frame();
        for (index, key) in keys.iter().enumerate() {
            let raw = match &changes[*key] {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            let shown = if *key == "archive_trigger" { tr_key("auditLog.archiveTriggers", &raw, &raw) } else { raw };
            table = table.child(info_row(
                change_label(key),
                div().child(SharedString::from(shown)).into_any_element(),
                index + 1 == keys.len(),
            ));
        }
        return Some(table.into_any_element());
    }
    if let (Some(before), Some(after)) = (
        changes.get("before").and_then(Value::as_object),
        changes.get("after").and_then(Value::as_object),
    ) {
        let mut keys: Vec<&String> = before.keys().chain(after.keys()).collect();
        keys.sort();
        keys.dedup();
        let changed: Vec<&String> = keys
            .into_iter()
            .filter(|key| before.get(*key).unwrap_or(&Value::Null) != after.get(*key).unwrap_or(&Value::Null))
            .collect();
        if changed.is_empty() {
            return Some(
                div()
                    .mt(px(4.0))
                    .italic()
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .child(tr("auditLog.noChangesDetected"))
                    .into_any_element(),
            );
        }
        let mut table = frame();
        // (label, old value, new value): a missing old value is a plain info row
        let mut rows: Vec<(String, Option<AnyElement>, AnyElement)> = Vec::new();
        for key in changed {
            let (old, new) = (before.get(key).unwrap_or(&Value::Null), after.get(key).unwrap_or(&Value::Null));
            if is_permission_key(key) {
                if let (Some(old), Some(new)) = (old.as_u64(), new.as_u64()) {
                    let removed = permission_names(old & !new);
                    let added = permission_names(new & !old);
                    let names = |list: Vec<String>| {
                        div().font(crate::theme::inter(FontWeight::MEDIUM)).child(SharedString::from(list.join(", "))).into_any_element()
                    };
                    if !removed.is_empty() {
                        rows.push((crate::i18n::tr("auditLog.removedPermissions").into(), None, names(removed)));
                    }
                    if !added.is_empty() {
                        rows.push((crate::i18n::tr("auditLog.addedPermissions").into(), None, names(added)));
                    }
                    continue;
                }
            }
            rows.push((change_label(key), Some(render_value(key, old)), render_value(key, new)));
        }
        let count = rows.len();
        for (index, (label, old, new)) in rows.into_iter().enumerate() {
            let last = index + 1 == count;
            table = table.child(match old {
                Some(old) => diff_row(label, old, new, last),
                None => info_row(label, new, last),
            });
        }
        return Some(table.into_any_element());
    }
    // flat key / value pairs, nested objects flattened under their own keys
    let mut entries: Vec<(String, Value)> = Vec::new();
    let mut keys: Vec<&String> = changes.keys().collect();
    keys.sort();
    for key in keys {
        match &changes[key] {
            Value::Object(nested) => entries.extend(nested.iter().map(|(sub, value)| (sub.clone(), value.clone()))),
            other => entries.push((key.clone(), other.clone())),
        }
    }
    if entries.is_empty() {
        return None;
    }
    let mut table = frame();
    let count = entries.len();
    for (index, (key, value)) in entries.iter().enumerate() {
        table = table.child(info_row(change_label(key), render_value(key, value), index + 1 == count));
    }
    Some(table.into_any_element())
}

/// One row of the virtualized audit list.
enum AuditItem {
    Day(String),
    Cards { start: usize, end: usize, pad: f32 },
    More,
}

impl HomeView {
    fn ss_audit_avatar_14(&mut self, url: Option<&str>, cx: &mut Context<Self>) -> Option<AnyElement> {
        url.filter(|u| !u.is_empty()).and_then(|url| self.images.get(url, 14, cx)).map(|image| {
            gpui::img(image).size(px(14.0)).flex_none().rounded_full().object_fit(gpui::ObjectFit::Cover).into_any_element()
        })
    }

    /// `EntryDetail`.
    fn ss_audit_detail(&mut self, entry: &AuditLogEntry, show_actor: bool, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let target = target_name(entry);
        let has_target = entry.target.is_some() || entry.target_type == "forum_post";
        let actor_avatar = if show_actor { self.ss_audit_avatar_14(entry.actor.avatar_url.as_deref(), cx) } else { None };
        let target_avatar = self.ss_audit_avatar_14(entry.target.as_ref().and_then(|t| t.avatar_url.as_deref()), cx);
        let target_row = (show_actor || entry.target.is_some()).then(|| {
            div()
                .mb(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(show_actor, |row| {
                    row.child(
                        div()
                            .mr(px(4.0))
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .children(actor_avatar)
                            .child(div().text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_muted()).child(SharedString::from(actor_name(entry))))
                            .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(icon("icons/lucide-arrow-right.svg", 14.0, Theme::text_muted()))),
                    )
                })
                .when(has_target, |row| {
                    row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .children(target_avatar)
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(target)),
                            ),
                    )
                })
        });
        let field = |title: &str, value: AnyElement, wide: bool| {
            let mut cell = div()
                .child(div().text_color(Theme::text_muted()).child(SharedString::from(title.to_owned())))
                .child(div().mt(px(2.0)).child(value));
            if wide {
                cell = cell.w_full();
            } else {
                cell = cell.w(gpui::relative(0.5));
            }
            cell
        };
        let mono = |text: &str| {
            div()
                .text_size(px(11.0))
                .line_height(px(16.5))
                .font_family("Consolas")
                .text_color(Theme::text_secondary())
                .child(SharedString::from(text.to_owned()))
                .into_any_element()
        };
        let mut grid = div().flex().flex_wrap().gap_y(px(8.0)).text_size(px(12.0)).line_height(px(16.0));
        grid = grid
            .child(field(tr("auditLog.targetId"), mono(&entry.target_id), false))
            .child(field(tr("auditLog.entryId"), mono(&entry.id), false));
        if let Some(reason) = entry.reason.as_ref().filter(|r| !r.is_empty()) {
            grid = grid.child(field(
                tr("auditLog.reason"),
                div().text_color(Theme::text_secondary()).child(SharedString::from(reason.clone())).into_any_element(),
                true,
            ));
        }
        if let Some(changes) = entry.changes.as_ref().filter(|c| !c.is_empty()) {
            let parents: Vec<String> = changes
                .iter()
                .filter(|(_, v)| v.is_object())
                .map(|(k, _)| change_label(k))
                .collect();
            let suffix = (!parents.is_empty()).then(|| format!(" ({})", parents.join(", ")));
            let body = div()
                .child(
                    div()
                        .flex()
                        .text_color(Theme::text_muted())
                        .child(tr("auditLog.changes"))
                        .children(suffix.map(|text| {
                            div().text_color(alpha(Theme::text_muted(), 0.6)).child(SharedString::from(text))
                        })),
                )
                .children(changes_display(entry))
                .w_full();
            grid = grid.child(body);
        }
        div()
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(alpha(Theme::border_default(), 0.5))
            .children(target_row)
            .child(grid)
            .into_any_element()
    }

    /// One entry: its row (`AuditLogCard`) and, expanded, its detail. `inline` drops the own border (grouped runs).
    fn ss_audit_entry(&mut self, entry: &AuditLogEntry, open: bool, inline: bool, last: bool, cx: &mut Context<Self>) -> AnyElement {
        let meta = super::audit::meta(&entry.action);
        let id = entry.id.clone();
        let actor_avatar = self.ss_audit_avatar_14(entry.actor.avatar_url.as_deref(), cx);
        let target_avatar = self.ss_audit_avatar_14(entry.target.as_ref().and_then(|t| t.avatar_url.as_deref()), cx);
        let has_target = entry.target.is_some() || entry.target_type == "forum_post";
        let date = chrono::DateTime::parse_from_rfc3339(&entry.created_at).ok().map(|date| {
            use chrono::{Datelike, Timelike};
            let local = date.with_timezone(&chrono::Local);
            let ymd = crate::dates::Ymd { y: local.year(), m: local.month(), d: local.day() };
            format!("{} {:02}:{:02}", crate::dates::label(ymd, crate::dates::DateStyle::DayMonth), local.hour(), local.minute())
        });
        let small = |text: String| {
            div().text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_muted()).child(SharedString::from(text))
        };
        let head = div()
            .id(SharedString::from(format!("ss-audit-entry-{id}")))
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .cursor_pointer()
            .child(action_icon(&meta))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(action_label(&entry.action))),
                            )
                            .child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(4.0))
                                    .bg(alpha(Theme::surface_overlay(), 0.5))
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(tr_key("auditLog.targetTypes", &entry.target_type, &entry.target_type))),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().flex().items_center().gap(px(4.0)).children(actor_avatar).child(small(actor_name(entry))))
                            .when(has_target, |line| {
                                line.child(icon("icons/lucide-arrow-right.svg", 14.0, Theme::text_muted())).child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .children(target_avatar)
                                        .child(small(target_name(entry))),
                                )
                            })
                            .child(small("•".into()))
                            .child(small(date.unwrap_or_default())),
                    ),
            )
            .child(icon(
                if open { "icons/lucide-chevron-down.svg" } else { "icons/lucide-chevron-right.svg" },
                16.0,
                Theme::text_muted(),
            ))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(audit) = this.server_settings.as_mut().and_then(|s| s.audit.as_mut()) {
                    audit.toggle(&id);
                    cx.notify();
                }
            }));
        let mut block = div()
            .id(SharedString::from(format!("ss-audit-block-{}", entry.id)))
            .w_full()
            .flex()
            .flex_col()
            .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.3)))
            .when(!inline, |block| {
                block.rounded(px(12.0)).border_1().border_color(Theme::border_default()).overflow_hidden()
            })
            .when(inline && !last, |block| block.border_b_1().border_color(Theme::border_default()))
            .child(head);
        if open {
            block = block.child(self.ss_audit_detail(entry, false, cx));
        }
        block.into_any_element()
    }

    /// `SearchCombobox`: the trigger button and its popover.
    fn ss_audit_combobox(
        &self,
        id: &'static str,
        width: f32,
        is_action: bool,
        value: &str,
        icon_path: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tr = crate::i18n::tr;
        let (all_key, prefix) =
            if is_action { ("auditLog.allActions", "auditLog.actions") } else { ("auditLog.allTargets", "auditLog.targetTypes") };
        let title = if value == "all" { tr(all_key).to_owned() } else { tr_key(prefix, value, &value.replace('_', " ")) };
        Button::frame(id)
            .w(px(width))
            .h(px(36.0))
            .px(px(12.0))
            .gap(px(8.0))
            .justify_between()
            .rounded(px(8.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_overlay(), 0.4))
            .text_size(px(14.0))
            .line_height(px(20.0))
            .text_color(Theme::text_secondary())
            .cursor_pointer()
            .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.6)))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                if let Some(audit) = this.server_settings.as_mut().and_then(|s| s.audit.as_mut()) {
                    audit.open_filter(is_action, event.position(), cx);
                    audit.focus_search(window, cx);
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .min_w_0()
                    .children(icon_path.map(|path| icon(path, 14.0, Theme::text_muted())))
                    .child(div().truncate().child(SharedString::from(title))),
            )
            .child(icon("icons/lucide-chevron-down.svg", 14.0, Theme::text_muted()))
            .into_any_element()
    }

    /// The popover of an open combobox: the search row over the list of options.
    fn ss_audit_filter_popover(&self, audit: &AuditState, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tr = crate::i18n::tr;
        let (is_action, at) = audit.filter()?;
        let query = audit.search_text(cx).to_lowercase();
        let (current, all_key, prefix, options) = if is_action {
            (audit.action(), "auditLog.allActions", "auditLog.actions", super::audit_options::ACTIONS)
        } else {
            (audit.target(), "auditLog.allTargets", "auditLog.targetTypes", super::audit_options::TARGETS)
        };
        let search = audit.search_entity();
        let focus = search.clone();
        let header = div().p(px(8.0)).border_b_1().border_color(Theme::border_default()).child(
            div()
                .id("ss-audit-filter-search-box")
                .h(px(32.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_inset(), 0.4))
                .cursor_text()
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| focus.read(cx).focus(window))
                .child(icon("icons/solar-magnifer-bold-duotone.svg", 14.0, Theme::text_muted()))
                .child(div().flex_1().min_w_0().child(search)),
        );
        let option = |value: &'static str, title: String, cx: &mut Context<Self>| {
            let chosen = current == value;
            Button::frame(SharedString::from(format!("ss-audit-filter-{value}")))
                .w_full()
                .justify_start()
                .px(px(12.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .text_size(px(14.0))
                .line_height(px(20.0))
                .cursor_pointer()
                .when(chosen, |b| {
                    b.bg(Theme::accent_subtle())
                        .text_color(Theme::accent_primary_text())
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                })
                .when(!chosen, |b| {
                    b.text_color(Theme::text_secondary()).hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5)))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(audit) = this.server_settings.as_mut().and_then(|s| s.audit.as_mut()) {
                        audit.choose(is_action, value);
                    }
                    this.ss_audit_reload(cx);
                }))
                .child(SharedString::from(title))
        };
        let mut list = div().flex().flex_col().p(px(4.0)).child(option("all", tr(all_key).to_owned(), cx));
        let mut found = false;
        for value in options.iter().copied() {
            let title = tr_key(prefix, value, &value.replace('_', " "));
            if !query.is_empty() && !title.to_lowercase().contains(&query) && !value.contains(&query) {
                continue;
            }
            found = true;
            list = list.child(option(value, title, cx));
        }
        if !found {
            list = list.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .italic()
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(Theme::text_muted())
                    .child(tr("common.noResults")),
            );
        }
        let close = cx.entity();
        Some(
            crate::ui::popover(at)
                .width(px(224.0))
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.ss_audit_close_filter(cx);
                    })
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(header)
                        .child(div().id("ss-audit-filter-scroll").max_h(px(240.0)).overflow_y_scroll().child(list)),
                )
                .into_any_element(),
        )
    }

    pub(crate) fn ss_audit(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.ss_audit_ensure(cx);
        let tr = crate::i18n::tr;
        let Some(audit) = self.server_settings.as_ref().and_then(|s| s.audit.as_ref()) else { return div().into_any_element() };
        let (action, target) = (audit.action().to_owned(), audit.target().to_owned());
        let loading = audit.is_loading();
        let error = audit.error().map(str::to_owned);
        let rows = audit.rows().to_vec();
        let more = audit.has_more();
        let busy = audit.is_loading_more();
        let popover = self.ss_audit_filter_popover(audit, cx);
        let open: std::collections::HashSet<String> = audit.expanded_ids();

        // filters
        let toolbar = div()
            .flex()
            .flex_wrap()
            .gap(px(12.0))
            .child(self.ss_audit_combobox("ss-audit-action", 192.0, true, &action, Some("icons/solar-magnifer-bold-duotone.svg"), cx))
            .child(self.ss_audit_combobox("ss-audit-target", 160.0, false, &target, None, cx))
            .child(
                Button::frame("ss-audit-refresh")
                    .h(px(36.0))
                    .px(px(12.0))
                    .gap(px(8.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(alpha(Theme::surface_overlay(), 0.4))
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .text_color(Theme::text_secondary())
                    .when(loading, |b| b.opacity(0.5))
                    .when(!loading, |b| {
                        b.cursor_pointer()
                            .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.6)))
                            .on_click(cx.listener(|this, _, _, cx| this.ss_audit_reload(cx)))
                    })
                    .child(if loading {
                        crate::ui::spinner("ss-audit-refresh-sp", 14.0, Theme::text_secondary()).into_any_element()
                    } else {
                        icon("icons/lucide-refresh-cw.svg", 14.0, Theme::text_secondary()).into_any_element()
                    })
                    .child(tr("auditLog.refresh")),
            );

        let body: AnyElement = if loading {
            div()
                .py(px(64.0))
                .flex()
                .items_center()
                .justify_center()
                .child(crate::ui::spinner("ss-audit-loading", 32.0, Theme::text_muted()))
                .into_any_element()
        } else if let Some(error) = error {
            div()
                .py(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .text_center()
                .child(icon("icons/solar-danger-triangle-bold-duotone.svg", 40.0, Theme::status_error()))
                .child(
                    div()
                        .mt(px(12.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(tr("auditLog.errorTitle")),
                )
                .child(
                    div()
                        .mt(px(4.0))
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(error)),
                )
                .child(
                    Button::frame("ss-audit-retry")
                        .mt(px(16.0))
                        .px(px(16.0))
                        .py(px(8.0))
                        .rounded(px(8.0))
                        .bg(Theme::accent_primary())
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::on_accent_button())
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(Theme::accent_primary(), 0.9)))
                        .on_click(cx.listener(|this, _, _, cx| this.ss_audit_reload(cx)))
                        .child(tr("auditLog.retry")),
                )
                .into_any_element()
        } else if rows.is_empty() {
            div()
                .py(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .text_center()
                .child(icon("icons/solar-magnifer-bold-duotone.svg", 40.0, Theme::text_muted()))
                .child(
                    div()
                        .mt(px(12.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(tr("auditLog.noLogs")),
                )
                .child(
                    div()
                        .mt(px(4.0))
                        .text_size(px(14.0))
                        .line_height(px(20.0))
                        .text_color(Theme::text_muted())
                        .child(tr("auditLog.noLogsDesc")),
                )
                .into_any_element()
        } else {
            // Flatten into list items: day headers, single cards and runs of one category and actor that share a
            // frame. `pad` is the space below the item (8 inside a day, 20 between days and before "load more").
            let mut items: Vec<AuditItem> = Vec::new();
            let mut index = 0;
            while index < rows.len() {
                let day = super::audit::date_key(&rows[index].created_at);
                let mut end = index;
                while end < rows.len() && super::audit::date_key(&rows[end].created_at) == day {
                    end += 1;
                }
                items.push(AuditItem::Day(day));
                let mut start = index;
                while start < end {
                    let first = &rows[start];
                    let (category, actor) = (super::audit::meta(&first.action).category, first.actor.id);
                    let mut run_end = start + 1;
                    while run_end < end
                        && rows[run_end].actor.id == actor
                        && super::audit::meta(&rows[run_end].action).category == category
                    {
                        run_end += 1;
                    }
                    let last_in_day = run_end >= end;
                    let follows = !(last_in_day && end >= rows.len() && !more);
                    let pad = if !follows { 0.0 } else if last_in_day { 20.0 } else { 8.0 };
                    items.push(AuditItem::Cards { start, end: run_end, pad });
                    start = run_end;
                }
                index = end;
            }
            if more {
                items.push(AuditItem::More);
            }
            let key = (rows.len(), rows.first().map(|row| row.id.clone()).unwrap_or_default());
            let state = self
                .server_settings
                .as_mut()
                .and_then(|s| s.audit.as_mut())
                .map(|audit| audit.sync_list(items.len(), key))
                .unwrap_or_else(|| gpui::ListState::new(0, gpui::ListAlignment::Top, px(400.0)));
            let items = std::rc::Rc::new(items);
            let rows = std::rc::Rc::new(rows);
            let open = std::rc::Rc::new(open);
            let list = gpui::list(
                state.clone(),
                cx.processor(move |this, ix: usize, _window, cx| match &items[ix] {
                    AuditItem::Day(day) => {
                        let line = || div().h(px(1.0)).flex_1().bg(alpha(Theme::border_default(), 0.5));
                        div()
                            .w_full()
                            .pb(px(20.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(line())
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_size(px(12.0))
                                            .line_height(px(16.0))
                                            .font(crate::theme::inter(FontWeight::MEDIUM))
                                            .text_color(Theme::text_muted())
                                            .child(SharedString::from(super::audit::day_label(day))),
                                    )
                                    .child(line()),
                            )
                            .into_any_element()
                    }
                    AuditItem::Cards { start, end, pad } => {
                        let (start, end) = (*start, *end);
                        let card = if end - start == 1 {
                            let row = &rows[start];
                            this.ss_audit_entry(row, open.contains(&row.id), false, true, cx)
                        } else {
                            let mut frame = div()
                                .w_full()
                                .rounded(px(12.0))
                                .border_1()
                                .border_color(Theme::border_default())
                                .overflow_hidden()
                                .flex()
                                .flex_col();
                            for item in start..end {
                                frame = frame.child(this.ss_audit_entry(
                                    &rows[item],
                                    open.contains(&rows[item].id),
                                    true,
                                    item + 1 == end,
                                    cx,
                                ));
                            }
                            frame.into_any_element()
                        };
                        div().w_full().pb(px(*pad)).child(card).into_any_element()
                    }
                    AuditItem::More => {
                        // infinite scroll: the next page loads as soon as this row comes into (or near) view
                        if !busy {
                            let view = cx.entity();
                            cx.defer(move |cx| view.update(cx, |this, cx| this.ss_audit_more(cx)));
                        }
                        div()
                            .w_full()
                            .py(px(12.0))
                            .flex()
                            .justify_center()
                            .child(crate::ui::spinner("ss-audit-more-sp", 16.0, Theme::text_secondary()))
                            .into_any_element()
                    }
                }),
            )
            .size_full();
            // the tab owns its scrolling: the list fills whatever the panel leaves below the filter row
            div()
                .relative()
                .w_full()
                .flex_1()
                .min_h_0()
                .child(list)
                .child(crate::ui::scrollbar(
                    "ss-audit-scrollbar",
                    crate::ui::ScrollMetrics::from_list(&state),
                    crate::ui::ScrollTarget::List(state),
                ))
                .into_any_element()
        };

        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(toolbar)
            .child(body)
            .children(popover)
            .into_any_element()
    }
}

