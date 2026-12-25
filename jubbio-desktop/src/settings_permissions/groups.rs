//! Permission groups in React PermissionManager order.
use super::*;

type Group = (&'static str, &'static str, &'static [&'static str]);

fn definitions(kind: &str) -> Vec<Group> {
    let app_management: Group = ("app-management", "Moderation", &["MANAGE_CHANNELS"]);
    if kind == "app" {
        return vec![
            ("app-access", "Access", &["VIEW_CHANNEL", "SEND_MESSAGES"]),
            app_management,
        ];
    }
    if kind == "url" {
        return vec![("access", "Access", &["VIEW_CHANNEL"])];
    }
    let mut groups: Vec<Group> = vec![];
    let voice = matches!(kind, "voice" | "stage" | "category");
    if voice {
        groups.push(("access", "VoiceAccess", &["VIEW_CHANNEL", "CONNECT"]));
        groups.push(("voice", "Voice", if matches!(kind, "stage" | "category") {
            &["SPEAK", "USE_VAD", "PRIORITY_SPEAKER", "REQUEST_TO_SPEAK"]
        } else {
            &["SPEAK", "USE_VAD", "PRIORITY_SPEAKER"]
        }));
        groups.push(("video", "VideoStream", &["STREAM", "SHARE_CAMERA"]));
    } else {
        groups.push(("access", "Access", &["VIEW_CHANNEL"]));
    }
    groups.push((
        "messaging",
        "Messaging",
        &[
            "SEND_MESSAGES",
            "READ_MESSAGE_HISTORY",
            "EMBED_LINKS",
            "ATTACH_FILES",
            "SEND_POLLS",
            "SEND_STICKERS",
            "USE_SLASH_COMMANDS",
        ],
    ));
    if matches!(kind, "category" | "text" | "forum" | "announcement") {
        groups.push((
            "threads",
            "Threads",
            &["CREATE_THREADS", "SEND_MESSAGES_IN_THREADS", "MANAGE_THREADS"],
        ));
    }
    groups.push((
        "interaction",
        "Interaction",
        &[
            "ADD_REACTIONS",
            "USE_EXTERNAL_EMOJIS",
            "USE_EXTERNAL_STICKERS",
            "MENTION_EVERYONE",
        ],
    ));
    if voice {
        groups.push((
            "moderation",
            "VoiceModeration",
            if kind == "stage" {
                &["MANAGE_MESSAGES", "MUTE_MEMBERS", "DEAFEN_MEMBERS", "MOVE_MEMBERS", "MANAGE_CHANNELS"]
            } else {
                &["MANAGE_MESSAGES", "MUTE_MEMBERS", "DEAFEN_MEMBERS", "MOVE_MEMBERS"]
            },
        ));
    } else {
        groups.push(("moderation", "Moderation", &["MANAGE_MESSAGES"]));
    }
    if kind == "category" {
        groups.push(app_management);
    }
    groups
}

pub(super) fn groups(kind: &str) -> Vec<PermissionGroup> {
    definitions(kind)
        .into_iter()
        .map(|(id, label, keys)| PermissionGroup {
            id,
            label: if id.starts_with("app-") {
                if id == "app-access" {
                    crate::i18n::tr("appPermissions.accessGroup")
                } else {
                    crate::i18n::tr("appPermissions.manageGroup")
                }
                .to_owned()
            } else {
                tr(&format!("roles.permission{label}")).to_owned()
            },
            description: if id.starts_with("app-") {
                if id == "app-access" {
                    crate::i18n::tr("appPermissions.accessGroupDesc")
                } else {
                    crate::i18n::tr("appPermissions.manageGroupDesc")
                }
                .to_owned()
            } else {
                tr(&format!("roles.permission{label}Description")).to_owned()
            },
            rows: keys
                .iter()
                .filter_map(|key| crate::server_settings_perms::find(key))
                .map(|p| PermissionRow {
                    bit: p.bit,
                    label: if kind == "app" && p.key == "SEND_MESSAGES" {
                        crate::i18n::tr("appPermissions.useApp").to_owned()
                    } else {
                        crate::server_settings_perms::label(p)
                    },
                    description: if kind == "app" && p.key == "SEND_MESSAGES" {
                        crate::i18n::tr("appPermissions.useAppDesc").to_owned()
                    } else {
                        let section = if kind == "category" { "categoryPermDesc" } else { "channelPermDesc" };
                        crate::i18n::lookup(&format!("roles.{section}.{}", p.key)).map(str::to_owned)
                            .unwrap_or_else(|| crate::server_settings_perms::desc(p))
                    },
                })
                .collect(),
        })
        .collect()
}

#[test]
fn stage_moderation_and_request_permissions_survive_grouping() {
    let includes = |kind: &str, key: &str| definitions(kind).iter().any(|(_, _, keys)| keys.contains(&key));
    assert!(includes("stage", "REQUEST_TO_SPEAK") && includes("category", "REQUEST_TO_SPEAK"));
    assert!(includes("stage", "MANAGE_CHANNELS") && includes("stage", "MUTE_MEMBERS"));
    assert!(!includes("voice", "REQUEST_TO_SPEAK") && !includes("announcement", "CONNECT"));
    assert!(includes("announcement", "SEND_MESSAGES") && includes("announcement", "MANAGE_MESSAGES"));
    assert!(groups("stage").iter().flat_map(|g| &g.rows).any(|row| row.bit == 1 << 32));
}

#[test]
fn url_channel_permissions_only_cover_visibility() {
    assert_eq!(definitions("url"), vec![("access", "Access", &["VIEW_CHANNEL"][..])]);
}
