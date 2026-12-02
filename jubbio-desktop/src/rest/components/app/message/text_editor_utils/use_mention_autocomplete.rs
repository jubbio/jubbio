use super::types::MentionablesResponse;
use crate::app_api::react::Request;
use crate::app_api::{ApiError, AppApi};

/// MemberHandler.GetMentionables requires a guild id and accepts a query string;
/// cached members and UI permissions are not HTTP parameters.
pub fn list_mentionables(api: &AppApi, guild_id: &str, query: &str) -> Result<MentionablesResponse, ApiError> {
    api.execute_react(
        "src/components/app/message/textEditorUtils/useMentionAutocomplete.ts.useMentionAutocomplete#1",
        Request {
            bindings: &[("guildId", guild_id)],
            query: Some(&[("query", query)]),
            ..Default::default()
        },
    )?
    .json()
}
