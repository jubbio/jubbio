use crate::app_api::{
    react::{Request, RequestBody},
    ApiError, AppApi,
};
use serde::{Deserialize, Serialize};

// A JSON number forwarded over the MessagePack gateway can arrive as 1.0.
// Reject fractional or unsafe values without dropping a valid settings event.
fn wire_number<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: TryFrom<u64>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    crate::wire::uint(&value)
        .and_then(|n| T::try_from(n).ok())
        .ok_or_else(|| serde::de::Error::custom("invalid DM notification integer"))
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct DMNotificationSettings {
    #[serde(deserialize_with = "wire_number")]
    pub notification_level: u8,
    pub muted: bool,
    #[serde(deserialize_with = "wire_number")]
    pub mute_until: i64,
    pub calls_muted: bool,
    #[serde(deserialize_with = "wire_number")]
    pub updated_at: i64,
}

impl DMNotificationSettings {
    pub fn muted_at(self, now: i64) -> bool {
        self.muted && (self.mute_until == 0 || self.mute_until > now)
    }

    pub fn allows_message(self, mentioned: bool, now: i64) -> bool {
        !self.muted_at(now) && (self.notification_level == 0 || (self.notification_level == 1 && mentioned))
    }

    pub fn allows_call(self, now: i64) -> bool {
        !self.muted_at(now) && !self.calls_muted
    }
}

#[derive(Deserialize)]
pub struct DMNotificationUpdate {
    pub channel_id: String,
    pub user_id: String,
    pub notification_settings: DMNotificationSettings,
}

impl DMNotificationUpdate {
    pub fn valid_for(&self, user: i64) -> bool {
        self.user_id == user.to_string()
            && self.channel_id.parse::<u64>().is_ok_and(|id| id > 0)
            && self.notification_settings.notification_level <= 2
            && self.notification_settings.mute_until >= 0
            && self.notification_settings.updated_at > 0
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DMNotificationPatch {
    NotificationLevel(u8),
    MuteDurationSeconds(i64),
    CallsMuted(bool),
}

pub fn update_dm_notifications(
    api: &AppApi,
    user: i64,
    channel: &str,
    patch: DMNotificationPatch,
) -> Result<DMNotificationUpdate, ApiError> {
    let update: DMNotificationUpdate = api
        .execute_react(
            "src/services/dm/notifications.ts.updateDMNotifications#1",
            Request {
                bindings: &[("channelId", channel)],
                body: Some(RequestBody::Json(serde_json::json!(patch))),
                ..Default::default()
            },
        )?
        .json()?;
    if !update.valid_for(user) || update.channel_id != channel {
        return Err(ApiError::local(crate::i18n::tr("auth.unexpectedError")));
    }
    Ok(update)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dm_preference_changes_accept_integral_gateway_numbers() {
        let mut data = serde_json::json!({"notification_level": 1.0, "muted": true, "calls_muted": false,
            "mute_until": 123.0, "updated_at": 1797152400000.0});
        let settings: DMNotificationSettings = serde_json::from_value(data.clone()).unwrap();
        assert_eq!(settings.updated_at, 1797152400000);
        data["notification_level"] = 1.5.into();
        assert!(serde_json::from_value::<DMNotificationSettings>(data).is_err());
    }

    #[test]
    fn dm_mute_expires_into_saved_message_and_call_choices() {
        let mut settings = DMNotificationSettings {
            notification_level: 1,
            muted: true,
            mute_until: 50,
            ..Default::default()
        };
        assert!(!settings.allows_message(true, 49));
        assert!(!settings.allows_call(49));
        assert!(settings.allows_message(true, 50));
        assert!(!settings.allows_message(false, 50));
        assert!(settings.allows_call(50));
        settings.calls_muted = true;
        assert!(!settings.allows_call(50));
        settings.mute_until = 0;
        assert!(!settings.allows_message(true, 100));
        assert_eq!(
            serde_json::json!(DMNotificationPatch::MuteDurationSeconds(-1)),
            serde_json::json!({"mute_duration_seconds":-1})
        );
    }
}
