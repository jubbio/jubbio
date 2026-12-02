//! Friend events applied to the friend list as they come (`useAppEvents.ts`): an accepted request brings the person in the event, a
//! removal takes them out, `friend_added` (ids only) changes nothing. The list is loaded again only when it lacks somebody it
//! should have.
use crate::app_api::{Friend, FriendMetadata};
use crate::home::HomeView;
use serde_json::Value;

/// The other person of a friend event (`user_id === me ? friend_id : user_id`).
pub(crate) fn other_user(data: &Value, me: i64) -> Option<i64> {
    let user = crate::wire::id(&data["user_id"]).and_then(|id| id.parse::<i64>().ok());
    let friend = crate::wire::id(&data["friend_id"]).and_then(|id| id.parse::<i64>().ok());
    match (user, friend) {
        (Some(user), Some(friend)) => Some(if user == me { friend } else { user }),
        (Some(user), None) => Some(user).filter(|user| *user != me),
        (None, friend) => friend,
    }
}

/// The friend an accepted `friend_request_responded` describes (its `peer`), `None` for anything else.
pub(crate) fn accepted_friend(data: &Value) -> Option<Friend> {
    if data["status"].as_str() != Some("accepted") || !data["peer"].is_object() {
        return None;
    }
    let peer: FriendMetadata = serde_json::from_value(data["peer"].clone()).ok()?;
    (peer.id > 0).then(|| Friend { friend_id: peer.id, created_at: chrono::Utc::now().to_rfc3339(), friend_metadata: peer, ..Default::default() })
}

impl HomeView {
    /// `friend_request_responded`: an accepted request adds the person to the list.
    pub(crate) fn add_accepted_friend(&mut self, data: &Value) -> bool {
        let Some(friend) = accepted_friend(data) else { return false };
        let Some(home) = self.data_mut() else { return false };
        if home.friends.iter().any(|known| known.friend_id == friend.friend_id) {
            return false;
        }
        home.friends.push(friend);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_other_person_of_a_friend_event_is_not_me() {
        assert_eq!(other_user(&json!({"user_id": 1, "friend_id": 2}), 1), Some(2));
        assert_eq!(other_user(&json!({"user_id": "2", "friend_id": "1"}), 1), Some(2));
        assert_eq!(other_user(&json!({"friend_id": 5}), 1), Some(5));
        assert_eq!(other_user(&json!({"user_id": 1}), 1), None);
    }

    #[test]
    fn an_accepted_request_describes_the_new_friend() {
        let data = json!({"status": "accepted", "peer": {"id": 7, "username": "ali", "display_name": "Ali", "avatar_url": null, "bio": "merhaba"}});
        let friend = accepted_friend(&data).expect("a friend");
        assert_eq!((friend.friend_id, friend.friend_metadata.username.as_str(), friend.friend_metadata.bio.as_deref()), (7, "ali", Some("merhaba")));
        assert!(accepted_friend(&json!({"status": "declined", "peer": {"id": 7}})).is_none());
        assert!(accepted_friend(&json!({"status": "accepted"})).is_none());
    }
}
