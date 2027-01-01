//! Translate READY's wire projections to the view models, without bootstrap REST requests.
use crate::app_api::{DMChannel, DMParticipant, Friend, GuildSummary};
use crate::wire::id;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use serde::Deserialize;

/// A targeted guild-create dispatch can arrive after the first account snapshot.
pub(crate) fn add_joined_guild(guilds: &mut Vec<GuildSummary>, data: &Value, user_id: i64) {
    let row = data.get("guild").unwrap_or(data);
    let Ok(mut guild) = serde_json::from_value::<GuildSummary>(row.clone()) else { return };
    if guild.id.is_empty() || guild.name.trim().is_empty() || guilds.iter().any(|existing| existing.id == guild.id) {
        return;
    }
    if guild.is_owner.is_none() {
        guild.is_owner = id(&row["owner_id"])
            .or_else(|| id(&data["owner_id"]))
            .map(|owner| owner == user_id.to_string());
    }
    guilds.push(guild);
}

#[cfg(test)]
#[test]
fn late_guild_join_updates_the_rail_without_duplicating_a_snapshot_row() {
    let mut guilds = vec![GuildSummary { id: "100".into(), name: "Existing".into(), ..Default::default() }];
    let event = serde_json::json!({
        "guild": {"id": "494525759826698371", "name": "Jubbio"},
        "owner_id": "7"
    });
    add_joined_guild(&mut guilds, &event, 42);
    assert_eq!(guilds[0].id, "100");
    assert_eq!(guilds[1].id, "494525759826698371");
    assert_eq!(guilds[1].is_owner, Some(false));

    guilds[1].permissions = Some("1024".into());
    add_joined_guild(&mut guilds, &event, 42);
    assert_eq!(guilds.len(), 2);
    assert_eq!(guilds[1].permissions.as_deref(), Some("1024"));
}

pub(crate) struct AccountSnapshot {
    pub guilds: Option<Vec<GuildSummary>>,
    pub dms: Option<Vec<DMChannel>>,
    pub friends: Option<Vec<Friend>>,
}

impl AccountSnapshot {
    /// Missing/failed supplemental sections carry no information about a
    /// deletion. Never transfer a preview between different channel IDs.
    pub(crate) fn keep_missing_parts(
        &mut self, core: &Value, parts: &BTreeMap<String, Value>, previous: &crate::home::HomeData,
    ) {
        let missing = |name: &str| parts.get(name).is_none_or(|part| part["status"] != "ok");
        let previews = missing("READY_DM_PREVIEWS");
        let presence = missing("READY_PRESENCES");
        if !previews && !presence { return; }
        if let Some(dms) = self.dms.as_mut() {
            let old: HashMap<_,_> = previous.dms.iter().map(|dm| (dm.channel_id.as_str(), dm)).collect();
            for (dm, wire) in dms.iter_mut().zip(crate::wire::rows(&core["private_channels"])) {
                let Some(before) = old.get(dm.channel_id.as_str()) else { continue };
                if previews && wire.get("last_message").is_none() {
                    dm.last_message.clone_from(&before.last_message);
                }
                if presence {
                    let people: HashMap<_,_> = before.participants.iter().chain(before.participant.iter())
                        .map(|p| (p.user_id, p)).collect();
                    for person in dm.participants.iter_mut().chain(dm.participant.iter_mut()) {
                        if let Some(prev) = people.get(&person.user_id).filter(|_| person.presence.is_none()) {
                            person.presence.clone_from(&prev.presence);
                        }
                    }
                }
            }
        }
        if let Some(friends) = self.friends.as_mut().filter(|_| presence) {
            let old: HashMap<_,_> = previous.friends.iter().map(|f| (f.friend_id, f)).collect();
            for (friend, row) in friends.iter_mut().zip(crate::wire::rows(&core["friendship"]["friends"])) {
                if let Some(prev) = old.get(&friend.friend_id).filter(|_| row.get("presence").is_none()) {
                    friend.presence.clone_from(&prev.presence);
                }
            }
        }
    }
}
fn decode<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| format!("invalid READY data: {e}"))
}
/// Whether a gateway DM row is a group. React reads `is_group ?? type === 4`; the wire is not always
/// that tidy (a numeric / string flag, the type as a number or a word), and a group is the only DM
/// with an owner or with more than one other person, so those count too.
pub(crate) fn is_group_row(row: &Value, me: i64) -> bool {
    let flag = match &row["is_group"] {
        Value::Bool(flag) => Some(*flag),
        Value::Number(number) => Some(number.as_i64().is_some_and(|n| n != 0)),
        Value::String(text) => Some(matches!(text.to_ascii_lowercase().as_str(), "true" | "1")),
        _ => None,
    };
    if flag == Some(true) {
        return true;
    }
    let typed = match &row["type"] {
        Value::Number(number) => matches!(number.as_i64(), Some(3 | 4)),
        Value::String(text) => matches!(text.to_ascii_lowercase().as_str(), "3" | "4" | "group" | "group_dm" | "gdm"),
        _ => false,
    };
    if typed {
        return true;
    }
    let others = ["recipients", "participants"]
        .iter()
        .filter_map(|key| row[*key].as_array())
        .flatten()
        .filter(|person| crate::wire::id(&person["user_id"]).or_else(|| crate::wire::id(&person["id"])).and_then(|id| id.parse::<i64>().ok()) != Some(me))
        .count();
    let owned = crate::wire::id(&row["owner_id"]).and_then(|id| id.parse::<i64>().ok()).is_some_and(|id| id > 0);
    // An old direct channel can carry an owner but no other recipient.
    (owned && (others > 0 || flag.is_none() && row.get("type").is_none())) || others > 1
}

fn recipient(row: &Value) -> Result<DMParticipant, String> {
    let mut row = row.clone();
    row["user_id"] = row.get("id").cloned().unwrap_or(Value::Null);
    decode(row)
}
pub(crate) fn snapshot(core: &Value, parts: &BTreeMap<String, Value>, me: i64) -> Result<AccountSnapshot, String> {
    let guilds = core
        .get("guilds")
        .map(|rows| {
            // READY names the picture `icon` and the banner `banner`; the model reads `avatar_url` / `banner_url`.
            // Don't clone every channel, role and permission just to read the rail.
            let mut guilds = Vec::<GuildSummary>::deserialize(rows)
                .map_err(|e| format!("invalid READY guilds: {e}"))?;
            for (guild, row) in guilds.iter_mut().zip(crate::wire::rows(rows)) {
                if guild.avatar_url.as_deref().is_none_or(str::is_empty) {
                    guild.avatar_url = row["icon"].as_str().map(str::to_owned);
                }
                if guild.banner_url.as_deref().is_none_or(str::is_empty) {
                    guild.banner_url = row["banner"].as_str().map(str::to_owned);
                }
            }
            Ok::<_, String>(guilds)
        })
        .transpose()?;
    let mut friends=core["friendship"].get("friends").map(|rows|{
        let rows=rows.as_array().ok_or("READY friends must be an array")?;
        rows.iter().map(|row|{
            let friend_id=id(&row["id"]).ok_or("READY friend identity is missing")?;
            decode::<Friend>(json!({"friend_id":friend_id,"friend_metadata":row,"created_at":row["since"].as_str().unwrap_or_default(),"is_favorite":row["is_favorite"].as_bool().unwrap_or(false),"is_blocked":row["is_blocked_by_me"].as_bool().unwrap_or(false),"is_blocked_by":row["is_blocking_me"].as_bool().unwrap_or(false),"presence":row.get("presence")}))
        }).collect::<Result<Vec<_>,String>>()
    }).transpose()?;
    let mut dms = core
        .get("private_channels")
        .map(|rows| {
            rows.as_array()
                .ok_or("READY private_channels must be an array")?
                .iter()
                .map(|row| {
                    let channel_id = id(&row["id"]).ok_or("READY DM identity is missing")?;
                    let mut mapped = row.clone();
                    mapped["channel_id"] = json!(channel_id);
                    mapped["is_group"] = json!(is_group_row(row, me));
                    let mut dm: DMChannel = decode(mapped)?;
                    dm.participants = row["recipients"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(recipient)
                        .collect::<Result<Vec<_>, _>>()?;
                    if !dm.is_group {
                        dm.participant = dm.participants.iter().find(|user| user.user_id != me).cloned();
                    }
                    Ok(dm)
                })
                .collect::<Result<Vec<_>, String>>()
        })
        .transpose()?;
    if let Some(part) = parts.get("READY_PRESENCES").filter(|part| part["status"] == "ok") {
        let mut presence_by_user = HashMap::new();
        for row in part["users"].as_array().into_iter().flatten() {
            let Some(user) = id(&row["id"]).and_then(|id| id.parse::<i64>().ok()) else {
                continue;
            };
            // a user without a presence (missing or null) is skipped, it must not fail the whole snapshot
            let Some(presence) = row.get("presence").filter(|value| !value.is_null()) else { continue };
            let presence: crate::app_api::Presence = decode(presence.clone())?;
            presence_by_user.insert(user, (presence, row.get("custom_status").filter(|v| !v.is_null())));
        }
        for friend in friends.iter_mut().flatten() {
            if let Some((presence, status)) = presence_by_user.get(&friend.friend_id) {
                friend.presence = Some(presence.clone());
                friend.custom_status = status.cloned();
            }
        }
        for dm in dms.iter_mut().flatten() {
            for participant in dm.participants.iter_mut().chain(dm.participant.iter_mut()) {
                if let Some((presence, status)) = presence_by_user.get(&participant.user_id) {
                    participant.presence = Some(presence.clone());
                    participant.custom_status = status.cloned();
                }
            }
        }
    }
    let mut channels: HashMap<_, _> = dms.iter_mut().flatten().map(|dm| (dm.channel_id.clone(), dm)).collect();
    for kind in ["READY_DM_PREVIEWS", "READY_VOICE_STATES"] {
        if let Some(part) = parts.get(kind).filter(|part| part["status"] == "ok") {
            for row in part["private_channels"].as_array().into_iter().flatten() {
                if let Some(dm) = id(&row["id"]).and_then(|id| channels.get_mut(&id)) {
                    if let Some(value) = row.get("last_message") {
                        // Decode leniently: a malformed preview must NOT fail the whole snapshot.
                        if let Ok(decoded) = serde_json::from_value::<Option<crate::app_api::DMLastMessage>>(value.clone()) {
                            dm.last_message = decoded;
                        }
                    }
                    if let Some(value) = row.get("active_call") {
                        dm.active_call = (!value.is_null()).then(|| value.clone());
                    }
                }
            }
        }
    }
    if guilds
        .as_ref()
        .is_some_and(|rows| rows.iter().any(|row| row.id.is_empty()))
    {
        return Err("READY guild identity is missing".into());
    }
    Ok(AccountSnapshot { guilds, dms, friends })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_ready_populates_real_friend_and_dm_projections() {
        let core = json!({"guilds":[{"id":"10","name":"Guild"}],"friendship":{"friends":[{"id":2,"username":"friend","display_name":"Friend","is_favorite":true}]},"private_channels":[{"id":"20","type":1,"recipients":[{"id":"2","username":"friend","display_name":"Friend"}]}]});
        let parts = BTreeMap::from([
            (
                "READY_PRESENCES".into(),
                json!({"status":"ok","users":[{"id":"2","presence":{"status":"online","epoch":4},"custom_status":{"text":"status"}}]}),
            ),
            (
                "READY_DM_PREVIEWS".into(),
                json!({"status":"ok","private_channels":[{"id":"20","last_message":{"id":"30","content":"hello"}}]}),
            ),
        ]);
        let result = snapshot(&core, &parts, 1).unwrap();
        let friends = result.friends.unwrap();
        assert_eq!(friends[0].friend_id, 2);
        assert!(friends[0].is_favorite);
        assert_eq!(friends[0].presence.as_ref().unwrap().status, "online");
        let dms = result.dms.unwrap();
        assert_eq!(dms[0].channel_id, "20");
        assert_eq!(dms[0].participant.as_ref().unwrap().user_id, 2);
        assert_eq!(dms[0].last_message.as_ref().unwrap().content, "hello");
    }

    /// One odd row must not take the whole READY down with it: explicit `null`s and floats in the places the strict types read.
    #[test]
    fn nulls_and_floats_in_ready_rows_do_not_fail_the_snapshot() {
        let core = json!({
            "guilds": [{"id": "10", "name": null, "hide_offline": null, "member_count": 12.0}],
            "friendship": {"friends": [{"id": 2, "username": null, "display_name": null, "since": null, "is_favorite": null}]},
            "private_channels": [{"id": "20", "type": 1, "created_at": null, "recipients": [{"id": "2", "username": null, "display_name": null}]}]
        });
        let parts = BTreeMap::from([
            (
                "READY_PRESENCES".into(),
                // one user without a presence, one with a null status and epoch
                json!({"status": "ok", "users": [{"id": "9"}, {"id": "8", "presence": null}, {"id": "2", "presence": {"status": null, "updated_at": null, "epoch": null}}]}),
            ),
            (
                "READY_DM_PREVIEWS".into(),
                json!({"status": "ok", "private_channels": [{"id": "20", "last_message": {"id": "30", "content": null, "type": null, "author": {"id": 2, "is_booster": null}}}]}),
            ),
        ]);
        let result = snapshot(&core, &parts, 1).expect("the snapshot reads");
        assert_eq!(result.guilds.unwrap()[0].name, "");
        assert_eq!(result.friends.unwrap()[0].friend_metadata.username, "");
        let dms = result.dms.unwrap();
        assert_eq!(dms[0].created_at, "");
        assert_eq!(dms[0].participant.as_ref().unwrap().display_name, "");
        assert_eq!(dms[0].last_message.as_ref().unwrap().content, "");
    }
}
