use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use super::auth::User as UserWithSettings;
pub type DeepPartial = super::settings_model::UserSettingsPatch;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SettingsAPIUpdateSettingsOptions {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub silent: Option<bool>,
}

/// `GET /api/v1/auth/me`
pub fn get_settings(api: &AppApi) -> Result<DeepPartial, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "settings.SettingsAPI.getSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response
        .json::<UserWithSettings>()
        .map(|user| user.settings.unwrap_or_default())
}

/// `PATCH /api/v1/auth/me/settings`
pub fn update_settings(
    api: &AppApi,
    settings: &DeepPartial,
    options: Option<&SettingsAPIUpdateSettingsOptions>,
) -> Result<DeepPartial, ApiError> {
    let response = send_settings(api, settings, options)?;
    // The request itself succeeded here (HTTP errors returned above): a response body this client cannot
    // model must not make a saved change look failed (the unsaved-changes bar would never go away).
    Ok(response
        .json::<SettingsUpdatedResponse>()
        .map(|response| response.settings)
        .unwrap_or_default())
}

fn send_settings(
    api: &AppApi,
    settings: &DeepPartial,
    options: Option<&SettingsAPIUpdateSettingsOptions>,
) -> Result<crate::app_api::react::Response, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("settings".into(), to_json(&settings));
    if let Some(value) = options {
        args.insert("options".into(), to_json(&value));
    }
    api.execute_args_body(
        "settings.SettingsAPI.updateSettings#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )
}

/// Only decode the overlay section. Another device may have stored newer
/// preferences that this version cannot deserialize (e.g. a voice mode).
pub(crate) fn update_overlay(
    api: &AppApi,
    patch: super::settings_model::OverlaySettingsPatch,
) -> Result<Value, ApiError> {
    let body = DeepPartial { overlay: Some(patch), ..Default::default() };
    let mut reply: Value = send_settings(api, &body, None)?.json()?;
    if reply["success"] != true || !reply["settings"]["overlay"].is_object() {
        return Err(ApiError::local("missing overlay settings"));
    }
    let saved = reply["settings"]["overlay"].take();
    for key in ["directAlerts", "directPreview", "directSilentSharing"] {
        let changed = body.overlay.as_ref().and_then(|p| p.extensions.get(key));
        if changed.is_some_and(|value| *value != saved[key]) {
            return Err(ApiError::local("unconfirmed overlay setting"));
        }
    }
    Ok(saved)
}

/// auth-service/src/api/controllers/user.controller.js: updateUserSettings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsUpdatedResponse {
    pub success: bool,
    pub message: String,
    pub settings: DeepPartial,
}

pub fn update_voice_settings(
    api: &AppApi,
    voice: super::settings_model::VoiceSettingsPatch,
) -> Result<DeepPartial, ApiError> {
    update_settings(
        api,
        &DeepPartial {
            voice: Some(voice),
            ..Default::default()
        },
        None,
    )
}
pub fn update_notification_settings(
    api: &AppApi,
    notifications: super::settings_model::NotificationSettingsPatch,
) -> Result<DeepPartial, ApiError> {
    update_settings(
        api,
        &DeepPartial {
            notifications: Some(notifications),
            ..Default::default()
        },
        None,
    )
}
pub fn update_appearance_settings(
    api: &AppApi,
    appearance: super::settings_model::AppearanceSettingsPatch,
) -> Result<DeepPartial, ApiError> {
    update_settings(
        api,
        &DeepPartial {
            appearance: Some(appearance),
            ..Default::default()
        },
        None,
    )
}
pub fn update_home_settings(
    api: &AppApi,
    home: super::settings_model::HomeSettingsPatch,
    options: Option<&SettingsAPIUpdateSettingsOptions>,
) -> Result<DeepPartial, ApiError> {
    update_settings(
        api,
        &DeepPartial {
            mobile: Some(super::settings_model::MobileSettingsPatch {
                home: Some(home),
                ..Default::default()
            }),
            ..Default::default()
        },
        options,
    )
}
