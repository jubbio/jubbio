//! Group DM member sidebar, sharing the server's virtual list and member component.
use crate::{
    app_api::{DMChannel, DMParticipant},
    home::{Fetch, HomeView},
    members_sidebar::{list_state, sync_list, MemberSurface},
    server::{member_of, Line},
};
use gpui::{prelude::*, px, AnyElement, Bounds, Context, ListState, Pixels};
use serde_json::{json, Value};

pub(crate) struct GroupMembers {
    pub channel: String,
    pub rows: Fetch<Vec<Line>>,
    pub list: ListState,
    pub keys: crate::members_sidebar::MemberKeys,
    pub users: Vec<DMParticipant>,
    pub request: u64,
    pub revision: u64,
    detail_request: u64,
    pub transfer: Option<i64>,
    pub busy: bool,
}

/// Revalidate the owner and the live roster at confirmation time. The overlay
/// can outlive a member removal or a change of owner on another device.
fn can_change_group_member(dm: &DMChannel, roster: &[DMParticipant], channel: &str,
                           me: i64, user: i64, transfer: bool) -> bool {
    dm.is_group && dm.channel_id == channel && !channel.is_empty()
        && me > 0 && dm.owner_id == Some(me) && user > 0 && me != user
        && roster.iter().any(|p| p.user_id == user
            && (!transfer || !crate::chat::conversation_tools::bot(p)))
}

impl GroupMembers {
    pub(crate) fn new(dm: &DMChannel) -> Self {
        Self {
            channel: dm.channel_id.clone(),
            rows: Fetch::Loading,
            list: list_state(),
            keys: Default::default(),
            users: dm.participants.clone(),
            request: 0,
            revision: 0,
            detail_request: 0,
            transfer: None,
            busy: false,
        }
    }
}

impl HomeView {
    pub(crate) fn group_members_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.member_sidebar(MemberSurface::GroupDm, crate::server::CHANNEL_SIDE_PANEL_WIDTH, cx)
    }

    pub(crate) fn load_group_members(&mut self, cx: &mut Context<Self>) {
        let Some(group) = self.dm.as_mut().and_then(|dm| dm.group_members.as_mut()) else {
            return;
        };
        let request = crate::navigation::next_request_epoch();
        group.request = request;
        let revision = group.revision;
        let channel = group.channel.clone();
        let target = channel.clone();
        self.run_in_background(
            move |api| crate::rest::dm::get_group_dm_members(&api, &target),
            move |this, result, cx| {
                let owner = result.as_ref().ok().and_then(|response| {
                    response
                        .presence_groups
                        .iter()
                        .flat_map(|group| &group.members)
                        .find(|member| member.is_owner == Some(true))
                        .map(|member| member.user_id)
                });
                let Some(group) = this
                    .dm
                    .as_mut()
                    .and_then(|dm| dm.group_members.as_mut())
                    .filter(|g| g.channel == channel && g.request == request)
                else {
                    return;
                };
                if group.revision != revision {
                    this.load_group_members(cx);
                    return;
                }
                match result {
                    Ok(response) => {
                        let known = std::mem::take(&mut group.users);
                        let mut seen = std::collections::HashSet::new();
                        group.users = response
                            .presence_groups
                            .into_iter()
                            .flat_map(|group| group.members)
                            .filter(|member| member.user_id > 0 && seen.insert(member.user_id))
                            .map(|member| {
                                let raw = serde_json::to_value(&member).unwrap_or_default();
                                let mut person = DMParticipant {
                                    user_id: member.user_id,
                                    ..Default::default()
                                };
                                crate::profile_store::overlay_identity(&mut person, &raw);
                                person.presence = serde_json::from_value(raw["presence"].clone()).ok();
                                if let Some(previous) = known.iter().find(|previous| previous.user_id == person.user_id)
                                {
                                    crate::profile_store::fill_identity(&mut person, previous);
                                }
                                person
                            })
                            .collect();
                    }
                    Err(error) => {
                        group.rows = Fetch::Failed(error.message);
                        cx.notify();
                        return;
                    }
                }
                let members = group.users.clone();
                if let Some(dm) = this
                    .data_mut()
                    .and_then(|data| data.dms.iter_mut().find(|dm| dm.channel_id == channel))
                {
                    dm.participants.clone_from(&members);
                    dm.owner_id = owner.or(dm.owner_id);
                }
                this.rebuild_group_members(cx);
            },
            cx,
        );
    }

    pub(crate) fn rebuild_group_members(&mut self, cx: &mut Context<Self>) {
        let Some((channel, users, owner)) = self.dm.as_ref().and_then(|dm| {
            let group = dm.group_members.as_ref()?;
            Some((
                group.channel.clone(),
                group.users.clone(),
                self.data()?.dms.get(dm.index)?.owner_id,
            ))
        }) else {
            return;
        };
        self.sync_group_editor_members(&channel, &users, owner);
        let mut online = Vec::new();
        let mut offline = Vec::new();
        for mut person in users {
            if let Some(live) = self.stores.users.get(&person.user_id.to_string()) {
                crate::profile_store::overlay_identity(&mut person, live);
            }
            let live = self.stores.presence.get(&person.user_id.to_string());
            let status = live
                .and_then(|row| row["status"].as_str())
                .or_else(|| person.presence.as_ref().map(|presence| presence.status.as_str()))
                .unwrap_or("offline");
            let raw = json!({
                "user_id": person.user_id, "username": person.username, "display_name": person.display_name,
                "avatar_url": person.avatar_url, "is_bot": crate::chat::conversation_tools::bot(&person), "custom_status": person.custom_status,
                "presence": { "status": status, "mobile_online": person.presence.as_ref().and_then(|p| p.mobile_online) },
                "isOwner": owner == Some(person.user_id),
            });
            let is_online = matches!(status, "online" | "idle" | "dnd" | "streaming" | "mobile");
            let member = Line::Member(member_of(&raw, if is_online { "online" } else { "offline" }, 0));
            if is_online {
                online.push(member);
            } else {
                offline.push(member);
            }
        }
        let mut rows = Vec::new();
        for (key, members) in [("dm.membersOnline", online), ("dm.membersOffline", offline)] {
            if members.is_empty() {
                continue;
            }
            rows.push(Line::Header(format!("{} — {}", crate::i18n::tr(key), members.len()), key.to_owned()));
            rows.extend(members);
        }
        if let Some(group) = self.dm.as_mut().and_then(|dm| dm.group_members.as_mut()) {
            sync_list(&group.list, &mut group.keys, &rows);
            group.rows = Fetch::Ready(rows);
        }
        cx.notify();
    }

    pub(crate) fn group_member_identity(&self, user: i64) -> Option<DMParticipant> {
        self.dm
            .as_ref()?
            .group_members
            .as_ref()?
            .users
            .iter()
            .find(|person| person.user_id == user)
            .cloned()
    }

    pub(crate) fn open_group_member_popover(
        &mut self,
        user: i64,
        is_self: bool,
        anchor: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.open_user_popover(user, is_self, anchor, cx);
        let Some(channel) = self
            .dm
            .as_ref()
            .and_then(|dm| dm.group_members.as_ref())
            .map(|group| group.channel.clone())
        else {
            return;
        };
        let request = crate::navigation::next_request_epoch();
        if let Some(group) = self.dm.as_mut().and_then(|dm| dm.group_members.as_mut()) {
            group.detail_request = request;
        }
        let target = channel.clone();
        self.run_in_background(
            move |api| crate::rest::dm::get_group_dm_member_details(&api, &target, user),
            move |this, result, cx| {
                let Ok(detail) = result else { return };
                let Some(group) = this
                    .dm
                    .as_mut()
                    .and_then(|dm| dm.group_members.as_mut())
                    .filter(|g| g.channel == channel && g.detail_request == request)
                else {
                    return;
                };
                if let Some(person) = group.users.iter_mut().find(|person| person.user_id == user) {
                    if let Ok(raw) = serde_json::to_value(detail) {
                        crate::profile_store::overlay_identity(person, &raw);
                        if let Ok(presence) = serde_json::from_value(raw["presence"].clone()) {
                            person.presence = Some(presence);
                        }
                        this.stores
                            .profiles
                            .users
                            .entry(user)
                            .or_default()
                            .group_member_details
                            .insert(channel.clone(), raw);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    /// The conversation list follows a group's gateway events without a refetch (React
    /// `applyDMGroupUpdated` / `applyDMMemberLeft`): rename, picture, owner and added members
    /// (`dmgroup_updated`), and a member leaving or being removed (`member_left`, `member_removed`;
    /// when it is the signed-in user the conversation goes).
    pub(crate) fn dm_list_group_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) {
        if !matches!(kind, "dmgroup_updated" | "member_left" | "member_removed") {
            return;
        }
        // guild events share the names: a DM event has no (or a zero) guild
        if crate::wire::id(&data["guild_id"]).is_some_and(|guild| guild != "0") {
            return;
        }
        let Some(channel) = crate::wire::id(&data["channel_id"]) else { return };
        let me = self.data().map(|data| data.me.id);
        if kind != "dmgroup_updated" {
            let Some(user) = crate::wire::id(&data["user_id"]).and_then(|id| id.parse::<i64>().ok()) else { return };
            if Some(user) == me {
                self.remove_dm_card(&channel, cx);
            } else if let Some(dm) = self
                .data_mut()
                .and_then(|data| data.dms.iter_mut().find(|dm| dm.is_group && dm.channel_id == channel))
            {
                dm.participants.retain(|person| person.user_id != user);
            }
            cx.notify();
            return;
        }
        let changes = &data["changes"];
        let Some(dm) = self
            .data_mut()
            .and_then(|data| data.dms.iter_mut().find(|dm| dm.is_group && dm.channel_id == channel))
        else {
            return;
        };
        if let Some(name) = changes["name"].as_str() {
            dm.name = Some(name.to_owned());
        }
        if changes["avatar_url"].is_null() && changes.get("avatar_url").is_some() {
            dm.icon = None;
        } else if let Some(icon) = changes["avatar_url"].as_str() {
            dm.icon = (!icon.is_empty()).then(|| icon.to_owned());
        }
        if let Some(owner) = crate::wire::id(&changes["owner_id"]).and_then(|id| id.parse::<i64>().ok()).filter(|id| *id > 0) {
            dm.owner_id = Some(owner);
        }
        for raw in changes["members_added"].as_array().into_iter().flatten() {
            let Some(user) = crate::wire::id(&raw["user_id"])
                .or_else(|| crate::wire::id(&raw["id"]))
                .and_then(|id| id.parse::<i64>().ok())
                .filter(|id| *id > 0)
            else {
                continue;
            };
            // a partial update must not clear what is already known
            if let Some(known) = dm.participants.iter_mut().find(|person| person.user_id == user) {
                let mut next = known.clone();
                crate::profile_store::overlay_identity(&mut next, raw);
                *known = next;
            } else {
                let mut person = DMParticipant { user_id: user, ..Default::default() };
                crate::profile_store::overlay_identity(&mut person, raw);
                person.presence = serde_json::from_value(raw["presence"].clone()).ok();
                dm.participants.push(person);
            }
        }
        cx.notify();
    }

    pub(crate) fn group_members_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) {
        if matches!(kind, "presence_update" | "user_updated") {
            self.rebuild_group_members(cx);
            return;
        }
        if !matches!(kind, "dmgroup_updated" | "member_left" | "member_removed" | "dm_updated") {
            return;
        }
        let Some(channel) = crate::wire::id(&data["channel_id"]) else {
            return;
        };
        let Some(group) = self
            .dm
            .as_mut()
            .and_then(|dm| dm.group_members.as_mut())
            .filter(|g| g.channel == channel)
        else {
            return;
        };
        group.revision = group.revision.wrapping_add(1);
        if matches!(kind, "member_left" | "member_removed") {
            if let Some(user) = crate::wire::id(&data["user_id"]).and_then(|id| id.parse::<i64>().ok()) {
                group.users.retain(|person| person.user_id != user);
                if self
                    .user_popover
                    .as_ref()
                    .is_some_and(|popover| popover.user_id == user)
                {
                    self.user_popover = None;
                }
            }
        } else {
            let changes = data.get("changes").unwrap_or(data);
            for raw in changes["members_added"].as_array().into_iter().flatten() {
                let Some(user) = crate::wire::id(&raw["user_id"])
                    .or_else(|| crate::wire::id(&raw["id"]))
                    .and_then(|id| id.parse::<i64>().ok())
                else {
                    continue;
                };
                if group.users.iter().any(|person| person.user_id == user) {
                    continue;
                }
                let mut person = DMParticipant {
                    user_id: user,
                    ..Default::default()
                };
                crate::profile_store::overlay_identity(&mut person, raw);
                person.presence = serde_json::from_value(raw["presence"].clone()).ok();
                group.users.push(person);
            }
            if let Some(owner) = crate::wire::id(&changes["owner_id"]).and_then(|id| id.parse::<i64>().ok()) {
                if let Some(dm) = self
                    .data_mut()
                    .and_then(|data| data.dms.iter_mut().find(|dm| dm.channel_id == channel))
                {
                    dm.owner_id = Some(owner);
                }
            }
        }
        self.rebuild_group_members(cx);
        self.invalidate_group_rights(&channel, cx);
    }

    pub(crate) fn group_member_action(&mut self, user: i64, transfer: bool, cx: &mut Context<Self>) {
        let Some(channel) = self.dm.as_ref().and_then(|state| {
            let group = state.group_members.as_ref()?;
            let data = self.data()?;
            let dm = data.dms.get(state.index)?;
            can_change_group_member(dm, &group.users, &group.channel, data.me.id, user, transfer)
                .then(|| group.channel.clone())
        }) else { return };
        let Some(group) = self.dm.as_mut().and_then(|dm| dm.group_members.as_mut()) else {
            return;
        };
        if group.busy {
            return;
        }
        group.busy = true;
        let target = channel.clone();
        self.run_in_background(
            move |api| {
                if transfer {
                    crate::rest::dm::transfer_group_dm_ownership(
                        &api,
                        &target,
                        &crate::rest::dm::TransferGroupDMOwnershipPayload { new_owner_id: user },
                    )
                    .map(|_| ())
                } else {
                    crate::rest::dm::remove_group_dm_member(&api, &target, user).map(|_| ())
                }
            },
            move |this, result, cx| {
                if let Some(group) = this
                    .dm
                    .as_mut()
                    .and_then(|dm| dm.group_members.as_mut())
                    .filter(|g| g.channel == channel)
                {
                    group.busy = false;
                    if result.is_ok() {
                        group.transfer = None;
                        group.revision = group.revision.wrapping_add(1);
                        if !transfer {
                            group.users.retain(|person| person.user_id != user);
                        }
                    }
                }
                if result.is_ok() && transfer {
                    if let Some(dm) = this
                        .data_mut()
                        .and_then(|data| data.dms.iter_mut().find(|dm| dm.channel_id == channel))
                    {
                        dm.owner_id = Some(user);
                    }
                }
                if result.is_err() {
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("dm.operationFailed"), "", cx);
                }
                this.rebuild_group_members(cx);
                this.invalidate_group_rights(&channel, cx);
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn group_transfer_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let group = self.dm.as_ref()?.group_members.as_ref()?;
        let user = group.transfer?;
        let busy = group.busy;
        let data = self.data()?;
        let dm = data.dms.get(self.dm.as_ref()?.index)?;
        if !can_change_group_member(dm, &group.users, &group.channel, data.me.id, user, true) {
            self.dm.as_mut()?.group_members.as_mut()?.transfer = None;
            return None;
        }
        let person = group.users.iter().find(|p| p.user_id == user)?;
        let display = if person.display_name.trim().is_empty() { &person.username } else { &person.display_name };
        let title = dm.name
            .clone()
            .unwrap_or_else(|| crate::i18n::tr("groupDM.name").into());
        let view = cx.entity();
        let cancel = cx.entity();
        let dismiss = cx.entity();
        Some(
            crate::ui::confirm::ConfirmDialog::new("group-transfer", crate::i18n::tr("groupDM.transferOwnership"))
                .description(crate::i18n::format(
                    "groupDM.transferOwnershipConfirm",
                    &[("groupName", &title), ("newOwner", display)],
                ))
                .confirm_label(crate::i18n::tr("groupDM.transferBtn"))
                .body(
                    gpui::div()
                        .text_size(px(12.0))
                        .text_color(crate::theme::tw::amber_400())
                        .child(crate::i18n::tr("groupDM.transferWarning")),
                )
                .loading(busy)
                .cancel_disabled(busy)
                .disabled_reason(crate::i18n::tr("groupDM.transferring"))
                .warning()
                .on_confirm(move |_, _, cx| view.update(cx, |this, cx| this.group_member_action(user, true, cx)))
                .on_cancel(move |_, _, cx| {
                    cancel.update(cx, |this, cx| {
                        if let Some(group) = this
                            .dm
                            .as_mut()
                            .and_then(|dm| dm.group_members.as_mut())
                            .filter(|group| !group.busy)
                        {
                            group.transfer = None;
                        }
                        cx.notify();
                    })
                })
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |this, cx| {
                        if let Some(group) = this
                            .dm
                            .as_mut()
                            .and_then(|dm| dm.group_members.as_mut())
                            .filter(|group| !group.busy)
                        {
                            group.transfer = None;
                        }
                        cx.notify();
                    })
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod group_owner_tests {
    use super::*;

    #[test]
    fn transfer_requires_the_current_owner_and_an_existing_human_member() {
        let mut dm = DMChannel { is_group: true, channel_id: "42".into(), owner_id: Some(7), ..Default::default() };
        let users = vec![
            DMParticipant { user_id: 7, ..Default::default() },
            DMParticipant { user_id: 8, ..Default::default() },
            DMParticipant { user_id: 9, application_id: Some("209".into()), ..Default::default() },
        ];
        assert!(can_change_group_member(&dm, &users, "42", 7, 8, true));
        assert!(can_change_group_member(&dm, &users, "42", 7, 9, false));
        for (channel, me, target) in [("42", 7, 7), ("42", 7, 9), ("42", 7, 11), ("43", 7, 8), ("42", 8, 7)] {
            assert!(!can_change_group_member(&dm, &users, channel, me, target, true));
        }
        dm.owner_id = Some(8);
        assert!(!can_change_group_member(&dm, &users, "42", 7, 8, true));
        dm.is_group = false;
        assert!(!can_change_group_member(&dm, &users, "42", 8, 7, true));
    }
}
