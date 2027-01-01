//! DM commands are resolved per conversation, including group and personal
//! installations. A command offered on a server can have DM permission disabled.
pub(super) fn cache_key(guild: &str, channel: &str) -> String {
    if guild.is_empty() {
        format!("dm:{channel}")
    } else {
        guild.to_owned()
    }
}

pub(super) fn allowed(guild: &str, channel: &str, application: &str, dm_permission: bool) -> bool {
    !application.is_empty()
        && !channel.is_empty()
        && (!guild.is_empty() || application == super::BUILTIN || dm_permission)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_never_migrate_between_groups_direct_chats_and_servers() {
        assert_ne!(cache_key("", "8"), cache_key("", "9"));
        assert_ne!(cache_key("", "8"), cache_key("8", "9"));
        assert_eq!(cache_key("8", "9"), cache_key("8", "10"));
    }

    #[test]
    fn dm_permission_is_required_for_each_bot_even_if_its_server_command_is_available() {
        assert!(!allowed("", "44", "81", false));
        assert!(allowed("", "44", "81", true));
        assert!(allowed("8", "44", "81", false));
        assert!(allowed("", "44", super::super::BUILTIN, false));
        assert!(!allowed("8", "", "81", true));
        assert!(!allowed("8", "44", "", true));
    }
}
