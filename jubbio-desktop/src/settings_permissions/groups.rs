//! Permission groups in React PermissionManager order.
use super::*;

/// React PermissionManager's allow-list, rather than all guild-level permissions.
pub(super) fn groups(kind: &str) -> Vec<PermissionGroup> {
    let text: &[(&str, &str, &[&str])] = &[
        ("access", "Access", &["VIEW_CHANNEL"]),
        (
            "messaging",
            "Messaging",
            &[
                "SEND_MESSAGES",
                "READ_MESSAGE_HISTORY",
                "EMBED_LINKS",
                "ATTACH_FILES",
                "SEND_POLLS",
            ],
        ),
        (
            "threads",
            "Threads",
            &["CREATE_THREADS", "SEND_MESSAGES_IN_THREADS", "MANAGE_THREADS"],
        ),
        ("interaction", "Interaction", &["ADD_REACTIONS", "MENTION_EVERYONE"]),
        ("moderation", "Moderation", &["MANAGE_MESSAGES"]),
    ];
    let voice: &[(&str, &str, &[&str])] = &[
        ("access", "VoiceAccess", &["VIEW_CHANNEL", "CONNECT"]),
        ("voice", "Voice", &["SPEAK", "USE_VAD", "PRIORITY_SPEAKER"]),
        ("video", "VideoStream", &["STREAM", "SHARE_SCREEN", "SHARE_CAMERA"]),
        (
            "messaging",
            "Messaging",
            &["SEND_MESSAGES", "READ_MESSAGE_HISTORY", "EMBED_LINKS", "ATTACH_FILES"],
        ),
        ("interaction", "Interaction", &["ADD_REACTIONS", "MENTION_EVERYONE"]),
        (
            "moderation",
            "VoiceModeration",
            &["MUTE_MEMBERS", "DEAFEN_MEMBERS", "MOVE_MEMBERS", "MANAGE_MESSAGES"],
        ),
    ];
    let app: &[(&str, &str, &[&str])] = &[
        ("app-access", "Access", &["VIEW_CHANNEL", "SEND_MESSAGES"]),
        ("app-management", "Moderation", &["MANAGE_CHANNELS"]),
    ];
    let definitions = match kind {
        "voice" => voice,
        "app" => app,
        _ => text,
    };
    definitions
        .iter()
        .map(|(id, label, keys)| PermissionGroup {
            id,
            label: if kind == "app" {
                if *id == "app-access" {
                    crate::i18n::tr("appPermissions.accessGroup")
                } else {
                    crate::i18n::tr("appPermissions.manageGroup")
                }
                .to_owned()
            } else {
                tr(&format!("roles.permission{label}")).to_owned()
            },
            description: if kind == "app" {
                if *id == "app-access" {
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
                        crate::server_settings_perms::desc(p)
                    },
                })
                .collect(),
        })
        .collect()
}
