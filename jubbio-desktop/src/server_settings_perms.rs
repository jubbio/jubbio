//! Guild permission bit flags and their grouped UI metadata
//! (`components/app/server/settings/constants/permissions.ts`).
//!
//! The web stores a role's permissions as a single integer bitfield; the highest flag is `1 << 52`,
//! so the mask is a `u64` here (the React code widens to `BigInt` for the same reason). Labels and
//! descriptions come from the i18n catalog (`roles.permLabel.*` / `roles.permDesc.*`).

/// `(key, bit)` for every permission, in catalog order.
pub struct Perm {
    pub key: &'static str,
    pub bit: u64,
}

macro_rules! perm {
    ($key:literal, $bit:expr) => {
        Perm { key: $key, bit: $bit }
    };
}

pub const ADMINISTRATOR: u64 = 8;

/// Every permission (React `Permissions`), in declaration order.
pub const PERMS: &[Perm] = &[
    perm!("CREATE_INSTANT_INVITE", 1),
    perm!("KICK_MEMBERS", 2),
    perm!("BAN_MEMBERS", 4),
    perm!("ADMINISTRATOR", 8),
    perm!("MANAGE_CHANNELS", 16),
    perm!("MANAGE_GUILD", 32),
    perm!("ADD_REACTIONS", 64),
    perm!("VIEW_AUDIT_LOG", 128),
    perm!("VIEW_GUILD_INSIGHTS", 256),
    perm!("STREAM", 512),
    perm!("VIEW_CHANNEL", 1024),
    perm!("SEND_MESSAGES", 2048),
    perm!("SEND_TTS_MESSAGES", 4096),
    perm!("MANAGE_MESSAGES", 8192),
    perm!("EMBED_LINKS", 16384),
    perm!("ATTACH_FILES", 32768),
    perm!("READ_MESSAGE_HISTORY", 65536),
    perm!("USE_EXTERNAL_EMOJIS", crate::permissions::USE_EXTERNAL_EMOJIS),
    perm!("USE_EXTERNAL_STICKERS", crate::permissions::USE_EXTERNAL_STICKERS),
    perm!("USE_SLASH_COMMANDS", 262144),
    perm!("MENTION_EVERYONE", 524288),
    perm!("CONNECT", 1048576),
    perm!("SPEAK", 2097152),
    perm!("MUTE_MEMBERS", 4194304),
    perm!("DEAFEN_MEMBERS", 8388608),
    perm!("MOVE_MEMBERS", 16777216),
    perm!("USE_VAD", 33554432),
    perm!("CHANGE_CODEC", 67108864),
    perm!("AUDIO_QUALITY_ADMIN", 134217728),
    perm!("VIDEO_CALL", 268435456),
    perm!("SHARE_SCREEN", 536870912),
    perm!("SHARE_CAMERA", 1073741824),
    perm!("CONTROL_QUALITY", 2147483648),
    perm!("REQUEST_TO_SPEAK", 4294967296),
    perm!("MANAGE_EVENTS", 8589934592),
    perm!("ADD_MEMBERS", 17179869184),
    perm!("REMOVE_MEMBERS", 34359738368),
    perm!("CHANGE_GROUP_ICON", 68719476736),
    perm!("CHANGE_DM_SETTINGS", 137438953472),
    perm!("MANAGE_GROUP", 274877906944),
    perm!("USE_ACTIVITIES", 549755813888),
    perm!("MODERATE_MEMBERS", 1099511627776),
    perm!("MANAGE_ROLES", 2199023255552),
    perm!("MANAGE_EMOJIS", 4398046511104),
    perm!("SEND_STICKERS", crate::permissions::SEND_STICKERS),
    perm!("PRIORITY_SPEAKER", 8796093022208),
    perm!("CHANGE_SERVER_PROFILE", 17592186044416),
    perm!("MANAGE_NICKNAMES", 35184372088832),
    perm!("MANAGE_WEBHOOKS", 70368744177664),
    perm!("MANAGE_THREADS", 140737488355328),
    perm!("SEND_MESSAGES_IN_THREADS", 281474976710656),
    perm!("CREATE_THREADS", 562949953421312),
    perm!("SEND_POLLS", 1125899906842624),
];

/// A permission category (React `PermissionCategories`, minus `all`): a label i18n key and the
/// ordered permission keys it holds.
pub struct Category {
    pub key: &'static str,
    pub label_key: &'static str,
    pub perms: &'static [&'static str],
}

pub const CATEGORIES: &[Category] = &[
    Category {
        key: "important",
        label_key: "roles.catImportant",
        perms: &["MANAGE_GUILD", "MANAGE_ROLES", "MANAGE_CHANNELS", "MANAGE_EMOJIS", "MANAGE_WEBHOOKS"],
    },
    Category {
        key: "members",
        label_key: "roles.catMembers",
        perms: &["KICK_MEMBERS", "BAN_MEMBERS", "MODERATE_MEMBERS", "CHANGE_SERVER_PROFILE", "MANAGE_NICKNAMES"],
    },
    Category {
        key: "messages",
        label_key: "roles.catMessages",
        perms: &["SEND_MESSAGES", "READ_MESSAGE_HISTORY", "MANAGE_MESSAGES", "EMBED_LINKS", "ATTACH_FILES", "SEND_POLLS", "SEND_STICKERS", "USE_EXTERNAL_STICKERS", "USE_EXTERNAL_EMOJIS", "ADD_REACTIONS", "USE_SLASH_COMMANDS", "MENTION_EVERYONE"],
    },
    Category {
        key: "threads",
        label_key: "roles.catThreads",
        perms: &["CREATE_THREADS", "SEND_MESSAGES_IN_THREADS", "MANAGE_THREADS"],
    },
    Category {
        key: "voice",
        label_key: "roles.catVoice",
        perms: &["CONNECT", "SPEAK", "PRIORITY_SPEAKER", "MUTE_MEMBERS", "DEAFEN_MEMBERS", "MOVE_MEMBERS", "USE_VAD", "REQUEST_TO_SPEAK"],
    },
    Category {
        key: "video",
        label_key: "roles.catVideo",
        perms: &["STREAM", "SHARE_CAMERA"],
    },
    Category {
        key: "channels",
        label_key: "roles.catChannels",
        perms: &["VIEW_CHANNEL", "VIEW_AUDIT_LOG", "CREATE_INSTANT_INVITE"],
    },
    Category {
        key: "events",
        label_key: "roles.catEvents",
        perms: &["MANAGE_EVENTS"],
    },
];

/// Looks a permission up by its key.
pub fn find(key: &str) -> Option<&'static Perm> {
    PERMS.iter().find(|p| p.key == key)
}

/// Localized label for a permission (`roles.permLabel.<KEY>`).
pub fn label(p: &Perm) -> String {
    crate::i18n::tr_dynamic(&format!("roles.permLabel.{}", p.key)).to_owned()
}

/// Localized description for a permission (`roles.permDesc.<KEY>`).
pub fn desc(p: &Perm) -> String {
    crate::i18n::tr_dynamic(&format!("roles.permDesc.{}", p.key)).to_owned()
}

#[cfg(test)]
#[test]
fn request_to_speak_has_one_role_switch_and_translations_in_all_catalogs() {
    const KEY: &str = "REQUEST_TO_SPEAK";
    assert_eq!(find(KEY).unwrap().bit, 1u64 << 32);
    let groups: Vec<_> = CATEGORIES.iter().filter(|g| g.perms.contains(&KEY)).map(|g| g.key).collect();
    assert_eq!(groups, vec!["voice"]);
    let dir = std::path::Path::new(env!("JUBBIO_SHARED_SRC")).join("i18n/locales");
    let mut checked = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "json") || path.file_stem().is_none_or(|name| name.len() != 2) {
            continue;
        }
        let locale: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        for section in ["permLabel", "permDesc", "channelPermDesc", "categoryPermDesc"] {
            let text = locale["roles"][section][KEY].as_str().unwrap_or_default().trim();
            assert!(!text.is_empty() && !text.contains(KEY), "{path:?} {section}");
        }
        checked += 1;
    }
    assert!(checked >= 14);
}
