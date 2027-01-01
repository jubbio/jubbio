//! Small helpers of the gateway payloads (Slint client `realtime/wire.rs`).
use serde_json::Value;

pub(crate) fn id(value: &Value) -> Option<String> {
    crate::gateway::id_string(Some(value))
}

pub(crate) fn uint(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .or_else(|| u64::try_from(crate::gateway::safe_float_integer(value.as_number()?)?).ok())
}

pub(crate) fn rows(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub(crate) fn merge(target: &mut Value, patch: &Value) {
    if let (Some(target), Some(patch)) = (target.as_object_mut(), patch.as_object()) {
        for (key, value) in patch {
            if target.get(key) != Some(value) {
                target.insert(key.clone(), value.clone());
            }
        }
    }
}

use crate::app_api::{Channel, ChannelCategory};
use serde_json::json;

use crate::permissions::{ADMINISTRATOR, VIEW_CHANNEL, mask as bits, apply_overrides};

pub(crate) fn channels_with_permissions(guild: &Value, user: &str, (base,owner):(u64,bool)) -> Option<Vec<ChannelCategory>> {
    let list = guild["channels"].as_array()?;
    let roles: Vec<_> = rows(&guild["roles"]).iter().filter_map(id).collect();
    let everyone = rows(&guild["guild_roles"]).iter().find(|role| matches!(role["name"].as_str(), Some("all" | "@everyone"))).and_then(|role| id(&role["id"]));
    let categories = rows(&guild["categories"]);
    let mut groups = Vec::<ChannelCategory>::new();
    for row in list {
        let kind = match uint(&row["type"]) {
            Some(1 | 2) => "voice",
            Some(4) => continue,
            Some(5 | 10) => "announcement",
            Some(7) => "rules",
            Some(13) => "stage",
            Some(15) => "forum",
            Some(16) => "stream",
            Some(22) => "app",
            Some(23) => "url",
            _ => row["type"]
                .as_str()
                .filter(|kind| kind.parse::<u64>().is_err())
                .unwrap_or("text"),
        };
        if kind == "category" {
            continue;
        }
        let parent = id(&row["parent_id"])
            .or_else(|| id(&row["category_id"]))
            .unwrap_or_else(|| "0".into());
        let category = categories
            .iter()
            .find(|cat| id(&cat["id"]).as_ref() == Some(&parent));
        if parent != "0" && category.is_none() {
            continue;
        }
        let permissions = if owner || base & ADMINISTRATOR != 0 {
            u64::MAX
        } else if let Some(mask) = bits(&row["effective_permissions"]) {
            mask
        } else {
            let permissions = category.map_or(base, |category| {
                apply_overrides(base, category, everyone.as_deref(), &roles, user)
            });
            apply_overrides(permissions, row, everyone.as_deref(), &roles, user)
        };
        if permissions & VIEW_CHANNEL == 0 {
            continue;
        }
        let mut data = row.clone();
        // READY's parent_id denotes a category, unlike the REST Channel
        // parent_id for a thread. Preserve thread parents, normalize rooms.
        if kind != "thread" && (category.is_some() || parent == "0") {
            data["category_id"] = json!(&parent);
            data["parent_id"] = Value::Null;
        }
        data["type"] = json!(kind);
        data["effective_permissions"] = json!(permissions);
        data["fractional_position"] = json!(id(&row["fractional_position"])
            .or_else(|| id(&row["position"]))
            .unwrap_or_else(|| "a0".into()));
        let channel = match serde_json::from_value::<Channel>(data) {
            Ok(channel) => channel,
            Err(error) => {
                crate::diagnostics::record(&format!("Channel row skipped: {error}"));
                continue;
            }
        };
        if channel.id.is_empty() {
            continue;
        }
        if let Some(group) = groups.iter_mut().find(|group| group.category_id == parent) {
            group.channels.push(channel);
        } else {
            let category = category.unwrap_or(&Value::Null);
            groups.push(ChannelCategory {
                category_id: parent,
                category_name: category["name"].as_str().unwrap_or_default().into(),
                fractional_position: id(&category["fractional_position"])
                    .or_else(|| id(&category["position"])),
                channels: vec![channel],
                ..Default::default()
            });
        }
    }
    // Every category stays, even with no visible channel (web: processGuildData).
    for category in categories {
        let Some(category_id) = id(&category["id"]) else {
            continue;
        };
        if !groups.iter().any(|group| group.category_id == category_id) {
            groups.push(ChannelCategory {
                category_id,
                category_name: category["name"].as_str().unwrap_or_default().into(),
                fractional_position: id(&category["fractional_position"])
                    .or_else(|| id(&category["position"])),
                ..Default::default()
            });
        }
    }
    groups.sort_by(|a, b| {
        let key = |group: &ChannelCategory| {
            (
                group.category_id != "0",
                group
                    .fractional_position
                    .clone()
                    .unwrap_or_else(|| "a0".into()),
                group.category_id.clone(),
            )
        };
        key(a).cmp(&key(b))
    });
    for group in &mut groups {
        group
            .channels
            .sort_by(|a, b| (&a.fractional_position, &a.id).cmp(&(&b.fractional_position, &b.id)));
    }
    Some(groups)
}
