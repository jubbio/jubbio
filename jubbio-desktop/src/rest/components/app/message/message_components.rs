//! ComponentInteractionRequest in community-service/interaction_execution_handler.go.
use crate::app_api::react::{Request, RequestBody};
use crate::app_api::{ApiError, AppApi};
use crate::rest::components::app::interaction_modal::InteractionAccepted;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentTarget {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub application_id: Option<String>,
    pub custom_id: String,
    pub guild_id: Option<String>,
    pub channel_id: String,
    pub message_id: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum SelectType {
    String,
    User,
    Role,
    Mentionable,
    Channel,
}
impl From<SelectType> for u8 {
    fn from(kind: SelectType) -> Self {
        match kind {
            SelectType::String => 3,
            SelectType::User => 5,
            SelectType::Role => 6,
            SelectType::Mentionable => 7,
            SelectType::Channel => 8,
        }
    }
}
impl TryFrom<u8> for SelectType {
    type Error = &'static str;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            3 => Ok(Self::String),
            5 => Ok(Self::User),
            6 => Ok(Self::Role),
            7 => Ok(Self::Mentionable),
            8 => Ok(Self::Channel),
            _ => Err("invalid select component type"),
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectInteraction {
    #[serde(flatten)]
    pub target: ComponentTarget,
    pub component_type: SelectType,
    pub values: Vec<String>,
}
impl ComponentTarget {
    fn validate(&self) -> Result<(), ApiError> {
        if self.custom_id.is_empty() || self.channel_id.is_empty() || self.message_id.is_empty() {
            return Err(ApiError::local("custom_id, channel_id and message_id are required"));
        }
        Ok(())
    }
}
pub fn seek_progress(api: &AppApi, target: &ComponentTarget, position: u64) -> Result<InteractionAccepted, ApiError> {
    target.validate()?;
    let mut body = crate::rest::to_json(target);
    body["component_type"] = 100.into();
    body["position"] = position.into();
    submit_component(api, body)
}

pub fn press_button(api: &AppApi, target: &ComponentTarget) -> Result<InteractionAccepted, ApiError> {
    target.validate()?;
    let mut body = crate::rest::to_json(target);
    body["component_type"] = 2.into();
    body["values"] = serde_json::json!([]);
    submit_component(api, body)
}

fn submit_component(api: &AppApi, body: serde_json::Value) -> Result<InteractionAccepted, ApiError> {
    api.execute_react(
        "src/components/app/message/MessageComponents.tsx.<module>#1",
        Request {
            body: Some(RequestBody::Json(body)),
            ..Default::default()
        },
    )?
    .json()
}
pub fn choose_select_option(api: &AppApi, input: &SelectInteraction) -> Result<InteractionAccepted, ApiError> {
    input.target.validate()?;
    api.execute_react(
        "src/components/app/message/MessageComponents.tsx.<module>#2",
        Request {
            body: Some(RequestBody::Json(crate::rest::to_json(input))),
            ..Default::default()
        },
    )?
    .json()
}
