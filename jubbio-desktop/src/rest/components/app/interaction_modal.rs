//! ModalSubmitRequest and ModalSubmitComponent in interaction_execution_handler.go.
use crate::app_api::react::{Request, RequestBody};
use crate::app_api::{ApiError, AppApi};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModalSubmitRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interaction_id: Option<String>,
    pub application_id: String,
    pub custom_id: String,
    pub guild_id: Option<String>,
    pub channel_id: String,
    pub components: Vec<ModalSubmitComponent>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModalSubmitComponent {
    #[serde(rename = "type")]
    pub kind: ActionRowType,
    pub components: Vec<ModalSubmitTextInput>,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum ActionRowType {
    ActionRow,
}
impl From<ActionRowType> for u8 {
    fn from(_: ActionRowType) -> Self {
        1
    }
}
impl TryFrom<u8> for ActionRowType {
    type Error = &'static str;
    fn try_from(v: u8) -> Result<Self, Self::Error> {
        if v == 1 {
            Ok(Self::ActionRow)
        } else {
            Err("expected action row type 1")
        }
    }
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum TextInputType {
    TextInput,
}
impl From<TextInputType> for u8 {
    fn from(_: TextInputType) -> Self {
        4
    }
}
impl TryFrom<u8> for TextInputType {
    type Error = &'static str;
    fn try_from(v: u8) -> Result<Self, Self::Error> {
        if v == 4 {
            Ok(Self::TextInput)
        } else {
            Err("expected text input type 4")
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModalSubmitTextInput {
    #[serde(rename = "type")]
    pub kind: TextInputType,
    pub custom_id: String,
    pub value: String,
}
pub fn submit_modal(api: &AppApi, input: &ModalSubmitRequest) -> Result<InteractionAccepted, ApiError> {
    if input.application_id.is_empty()
        || input.custom_id.is_empty()
        || input.channel_id.is_empty()
        || input.components.is_empty()
    {
        return Err(ApiError::local(
            "modal application_id, custom_id, channel_id and components are required",
        ));
    }
    api.execute_react(
        "src/components/app/InteractionModal.tsx.InteractionModal#1",
        Request {
            body: Some(RequestBody::Json(crate::rest::to_json(input))),
            ..Default::default()
        },
    )?
    .json()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractionAccepted {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    pub token: String,
}
