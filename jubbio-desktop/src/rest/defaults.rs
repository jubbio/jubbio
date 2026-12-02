//! Defaults copied by hand from the corresponding React function signatures.
//! Missing arguments and explicit null are distinct, just as in JavaScript.
use serde_json::{json, Value};

pub(crate) fn apply(id: &str, scope: &mut Value) {
    let defaults = match id {
        "auditLog.getAuditLogs#1"
        | "auditLog.getPermissionAuditLogs#1"
        | "auditLog.getSecurityAuditLogs#1"
        | "dm.getDMMessages#1"
        | "guilds.getBannedMembers#1"
        | "message.getChannelMessages#1" => json!({"params": {}}),
        "developer.getApplications#1" => json!({"page": 1, "limit": 25}),
        "apps.scopedAppRequest#1" => json!({"method": "POST", "keepalive": false}),
        "auth.AuthAPI.getMe#1" => json!({"retryCount": 0}),
        "auth.AuthAPI.getBlockedUsers#1" => json!({"page": 1, "perPage": 20}),
        "devices.savePushToken#1" => json!({"platform": 1}),
        "directUploads.prepareDirectUploads#1"
        | "directUploads.prepareDirectUploads#2"
        | "directUploads.prepareDirectUploads.worker#1"
        | "directUploads.prepareDirectUploads#3" => json!({"kind": "message"}),
        "favoriteGifs.getFavoriteGifs#1" => json!({"page": 1, "perPage": 50}),
        "friends.getFriendList#1" => json!({"page": 1, "perPage": 50, "forceRefresh": false}),
        "friends.searchFriends#1" => json!({"page": 1, "perPage": 10}),
        "friends.getFriendRequests#1"
        | "friends.getSentFriendRequests#1"
        | "friends.getPendingFriendRequestsCount#1" => json!({"forceRefresh": false}),
        "gameActivity.GameActivityAPI.getProcessCatalog#1"
        | "gameActivity.GameActivityAPI.detectBatch#1"
        | "gameActivity.GameActivityAPI.suggestMapping#1" => json!({"platform": "windows"}),
        "gameActivity.GameActivityAPI.searchGames#1" => json!({"limit": 10}),
        "guilds.getMembersByRole#1" => json!({"page": 1, "perPage": 50}),
        "guilds.createApplicationQuestion#1" => json!({"required": true}),
        "onboarding.uploadOnboardingAsset#1" => json!({"kind": "icon"}),
        "subscriptions.subscribe#1" => json!({"confirmPrepaidConversion": false}),
        "tenor.getFeaturedGifs#1" | "tenor.searchGifs#1" => json!({"limit": 30}),
        "tenor.getAutocompleteSuggestions#1" | "tenor.getTrendingTerms#1" => json!({"limit": 10}),
        "tenor.getSearchSuggestions#1" => json!({"limit": 5}),
        "unread.acknowledgeMessage#1" => json!({"manual": false}),
        "unread.acknowledgeDMMessage#1" => json!({"messageId": "latest"}),
        _ => return,
    };
    if let (Some(scope), Value::Object(defaults)) = (scope.as_object_mut(), defaults) {
        for (key, value) in defaults {
            scope.entry(key).or_insert(value);
        }
    }
}
