//! Read-only audit of the generated types against the live backend, with the saved account:
//!   cargo test --bin Jubbio audit_against_the_live_backend -- --ignored --nocapture
//! Every GET request whose arguments can be filled from the account's own data is made, and the
//! response is compared with the type it decodes into. The report goes to target/payload-audit.txt.
use super::registry::AUDIT;
use crate::app_api::react::{contract, ClientKind, Target};
use crate::app_api::AppApi;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Duration;

fn label(parameter: &str) -> Option<String> {
    let text = parameter.trim();
    if text.starts_with('{') || text.starts_with('[') || text.starts_with("...") {
        return None;
    }
    Some(
        text.chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
            .collect(),
    )
}

fn required(parameter: &str) -> bool {
    let name_end = parameter
        .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
        .unwrap_or(parameter.len());
    let rest = parameter[name_end..].trim_start();
    !rest.starts_with('?') && !rest.contains(" = ") && !rest.starts_with('=')
}

#[test]
#[ignore]
fn audit_against_the_live_backend() {
    let (session, me) = crate::session::restore(None).expect("a saved account is needed");
    let api = AppApi::for_session(session, 0).unwrap();
    let guilds = api.list_guilds().unwrap_or_default();
    // a server the account owns answers most of the management reads
    let guild = guilds
        .iter()
        .find(|guild| guild.is_owner == Some(true))
        .or(guilds.first())
        .expect("a server is needed");
    let categories = api.list_channels(&guild.id).unwrap_or_default();
    let channels: Vec<_> = categories
        .iter()
        .flat_map(|category| category.channels.iter())
        .collect();
    let text_channel = channels
        .iter()
        .find(|channel| matches!(channel.channel_type.as_str(), "text" | ""))
        .map(|channel| channel.id.clone())
        .unwrap_or_default();
    let category = categories
        .iter()
        .find(|category| category.category_id != "0")
        .map(|category| category.category_id.clone())
        .unwrap_or_default();
    let messages = api
        .list_messages(
            &guild.id,
            &text_channel,
            &crate::app_api::MessageQuery {
                limit: Some(20),
                ..Default::default()
            },
        )
        .map(|page| page.messages)
        .unwrap_or_default();
    let message = messages.first().map(|message| message.id.clone()).unwrap_or_default();
    let dms = api.list_dm_channels().unwrap_or_default();
    let dm = dms.first().map(|dm| dm.channel_id.clone()).unwrap_or_default();
    let friends = api.list_friends(1, 20).map(|page| page.data).unwrap_or_default();
    let friend = friends.first().map(|friend| friend.friend_id).unwrap_or(me.id);

    let known: BTreeMap<&str, Value> = BTreeMap::from([
        ("guildId", json!(guild.id)),
        ("guild_id", json!(guild.id)),
        ("serverId", json!(guild.id)),
        ("channelId", json!(text_channel)),
        ("channel_id", json!(text_channel)),
        ("categoryId", json!(category)),
        ("messageId", json!(message)),
        ("message_id", json!(message)),
        ("userId", json!(friend)),
        ("user_id", json!(friend)),
        ("targetUserId", json!(friend)),
        ("friendId", json!(friend)),
        ("memberId", json!(friend)),
        ("dmChannelId", json!(dm)),
        ("limit", json!(25)),
        ("page", json!(1)),
        ("perPage", json!(20)),
        ("per_page", json!(20)),
        ("query", json!("a")),
        ("params", json!({})),
        ("opts", json!({})),
        ("options", json!({})),
        ("filters", json!({})),
    ]);

    let mut report: Vec<String> = Vec::new();
    let mut observed: BTreeMap<String, Value> = BTreeMap::new();
    let (mut asked, mut answered, mut skipped) = (0, 0, 0);
    for endpoint in &contract().unwrap().requests {
        if endpoint.method.as_deref() != Some("GET") || endpoint.client != ClientKind::Gateway {
            continue;
        }
        let parameters = endpoint.parameters.clone().unwrap_or_default();
        let mut args = serde_json::Map::new();
        let mut usable = true;
        for parameter in &parameters {
            let Some(name) = label(parameter) else {
                usable = false;
                break;
            };
            match known.get(name.as_str()) {
                Some(value) if !(value.as_str() == Some("") || value.is_null()) => {
                    args.insert(name, value.clone());
                }
                _ if required(parameter) => {
                    usable = false;
                    break;
                }
                _ => {}
            }
        }
        let Some((_, check)) = AUDIT.iter().find(|(id, _)| *id == endpoint.id) else {
            continue;
        };
        if !usable {
            skipped += 1;
            continue;
        }
        asked += 1;
        std::thread::sleep(Duration::from_millis(120));
        match api.execute_args(&endpoint.id, &Value::Object(args), Target::Gateway) {
            Ok(response) if response.status.is_success() => match response.json::<Value>() {
                Ok(value) => {
                    answered += 1;
                    observed.insert(endpoint.id.clone(), super::shape(&value));
                    let rows = check(&value);
                    if !rows.is_empty() {
                        report.push(format!("{}\n    {}", endpoint.id, rows.join("\n    ")));
                    }
                }
                Err(error) => report.push(format!("{}\n    not JSON: {}", endpoint.id, error.message)),
            },
            Ok(response) => report.push(format!("{}  (HTTP {})", endpoint.id, response.status.as_u16())),
            Err(error) => report.push(format!("{}  (error: {})", endpoint.id, error.message)),
        }
    }
    let summary = format!(
        "asked {asked}, answered {answered}, skipped {skipped} (arguments unknown); {} with differences or errors",
        report.len()
    );
    let text = format!("{summary}\n\n{}\n", report.join("\n"));
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("payload-audit.txt");
    let _ = std::fs::write(&path, &text);
    // Diagnostic response shapes only, with no account values or credentials.
    let observed_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("observed-schemas.json");
    let _ = std::fs::write(
        &observed_path,
        serde_json::to_string_pretty(&observed).unwrap_or_default(),
    );
    println!("{summary}\nreport: {}", path.display());
    assert!(
        report.is_empty(),
        "backend response differences remain; see {}",
        path.display()
    );
}
