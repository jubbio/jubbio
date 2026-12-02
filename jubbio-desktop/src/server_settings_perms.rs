//! Guild permission bit flags and their grouped UI metadata
//! (`components/app/server/settings/constants/permissions.ts`).
//!
//! The web stores a role's permissions as a single integer bitfield; the highest flag is `1 << 50`,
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
    perm!("USE_EXTERNAL_EMOJIS", 131072),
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
        perms: &["MANAGE_GUILD", "MANAGE_ROLES", "MANAGE_CHANNELS", "ADMINISTRATOR", "MANAGE_EMOJIS", "MANAGE_WEBHOOKS"],
    },
    Category {
        key: "members",
        label_key: "roles.catMembers",
        perms: &["KICK_MEMBERS", "BAN_MEMBERS", "MANAGE_MESSAGES", "MODERATE_MEMBERS", "ADD_MEMBERS", "REMOVE_MEMBERS", "CHANGE_SERVER_PROFILE", "MANAGE_NICKNAMES"],
    },
    Category {
        key: "messages",
        label_key: "roles.catMessages",
        perms: &["SEND_MESSAGES", "SEND_TTS_MESSAGES", "READ_MESSAGE_HISTORY", "EMBED_LINKS", "ATTACH_FILES", "ADD_REACTIONS", "USE_EXTERNAL_EMOJIS", "USE_SLASH_COMMANDS", "MENTION_EVERYONE", "SEND_POLLS"],
    },
    Category {
        key: "threads",
        label_key: "roles.catThreads",
        perms: &["CREATE_THREADS", "SEND_MESSAGES_IN_THREADS", "MANAGE_THREADS"],
    },
    Category {
        key: "voice",
        label_key: "roles.catVoice",
        perms: &["CONNECT", "SPEAK", "PRIORITY_SPEAKER", "MUTE_MEMBERS", "DEAFEN_MEMBERS", "MOVE_MEMBERS", "USE_VAD", "STREAM", "CHANGE_CODEC", "AUDIO_QUALITY_ADMIN"],
    },
    Category {
        key: "video",
        label_key: "roles.catVideo",
        perms: &["VIDEO_CALL", "SHARE_SCREEN", "SHARE_CAMERA", "CONTROL_QUALITY", "REQUEST_TO_SPEAK"],
    },
    Category {
        key: "channels",
        label_key: "roles.catChannels",
        perms: &["VIEW_CHANNEL", "VIEW_AUDIT_LOG", "VIEW_GUILD_INSIGHTS", "CREATE_INSTANT_INVITE"],
    },
    Category {
        key: "events",
        label_key: "roles.catEvents",
        perms: &["MANAGE_EVENTS", "USE_ACTIVITIES"],
    },
    Category {
        key: "groups",
        label_key: "roles.catGroups",
        perms: &["MANAGE_GROUP", "CHANGE_GROUP_ICON", "CHANGE_DM_SETTINGS"],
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
