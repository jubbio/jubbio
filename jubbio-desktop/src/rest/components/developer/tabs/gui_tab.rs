//! GUI publishing wire requests, checked against app-platform/http-server.js and gui-service.js.
use crate::app_api::react::{Request, RequestBody, Target};
use crate::app_api::{ApiError, AppApi};
use crate::rest::apps::{
    AppsAPIInstallationsResponseDataItem, AssetReceipt, AssetStored, BackendKey, GuiBundleFile, GuiVersion,
};
use crate::rest::services::apps::protocol::{AppCapability, AppManifest};
use crate::rest::{Ack, Data};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateGuiVersionRequest {
    pub manifest: AppManifest,
    #[serde(rename = "bundleHash")]
    pub bundle_hash: String,
}

pub fn list_gui_versions(api: &AppApi, application_id: &str) -> Result<Data<Vec<GuiVersion>>, ApiError> {
    api.execute_args_body(
        "src/components/developer/tabs/GuiTab.tsx.GuiTab.load#1",
        &json!({"application":{"id":application_id}}),
        Target::Gateway,
        None,
    )?
    .json()
}
pub fn list_gui_versions_after_change(api: &AppApi, application_id: &str) -> Result<Data<Vec<GuiVersion>>, ApiError> {
    api.execute_args_body(
        "src/components/developer/tabs/GuiTab.tsx.GuiTab#1",
        &json!({"application":{"id":application_id}}),
        Target::Gateway,
        None,
    )?
    .json()
}
pub fn revoke_gui_version(api: &AppApi, application_id: &str, version: &str) -> Result<Data<GuiVersion>, ApiError> {
    api.execute_args_body(
        "src/components/developer/tabs/GuiTab.tsx.GuiTab#2",
        &json!({"application":{"id":application_id},"row":{"version":version}}),
        Target::Gateway,
        None,
    )?
    .json()
}
pub fn create_backend_key(api: &AppApi, application_id: &str) -> Result<Data<BackendKey>, ApiError> {
    api.execute_args_body(
        "src/components/developer/tabs/GuiTab.tsx.GuiTab#3",
        &json!({"application":{"id":application_id}}),
        Target::Gateway,
        None,
    )?
    .json()
}
pub fn delete_backend_key(api: &AppApi, application_id: &str, key_id: &str) -> Result<Ack, ApiError> {
    api.execute_args_body(
        "src/components/developer/tabs/GuiTab.tsx.GuiTab#4",
        &json!({"application":{"id":application_id},"backendKey":{"id":key_id}}),
        Target::Gateway,
        None,
    )?
    .json()
}
pub fn list_gui_versions_before_publish(api: &AppApi, application_id: &str) -> Result<Data<Vec<GuiVersion>>, ApiError> {
    api.execute_args_body(
        "src/components/developer/tabs/GuiTab.tsx.GuiTab.publish#1",
        &json!({"application":{"id":application_id}}),
        Target::Gateway,
        None,
    )?
    .json()
}
pub fn create_gui_version(
    api: &AppApi,
    application_id: &str,
    input: &CreateGuiVersionRequest,
) -> Result<Data<GuiVersion>, ApiError> {
    api.execute_react(
        "src/components/developer/tabs/GuiTab.tsx.GuiTab.publish#2",
        Request {
            bindings: &[("application.id", application_id)],
            body: Some(RequestBody::Json(crate::rest::to_json(input))),
            ..Default::default()
        },
    )?
    .json()
}
pub fn upload_gui_asset(
    api: &AppApi,
    application_id: &str,
    version: &str,
    path: &str,
    bytes: &[u8],
) -> Result<Data<AssetStored>, ApiError> {
    api.execute_react(
        "src/components/developer/tabs/GuiTab.tsx.GuiTab.publish#3",
        Request {
            bindings: &[("application.id", application_id), ("parsed.version", version)],
            query: Some(&[("path", path)]),
            body: Some(crate::rest::raw_bytes(bytes)),
            ..Default::default()
        },
    )?
    .json()
}
pub fn confirm_gui_asset_receipt(
    api: &AppApi,
    application_id: &str,
    version: &str,
    files: &[GuiBundleFile],
) -> Result<Data<AssetReceipt>, ApiError> {
    api.execute_react(
        "src/components/developer/tabs/GuiTab.tsx.GuiTab.publish#4",
        Request {
            bindings: &[("application.id", application_id), ("parsed.version", version)],
            body: Some(RequestBody::Json(json!({"files":files}))),
            ..Default::default()
        },
    )?
    .json()
}
pub fn publish_gui_version(
    api: &AppApi,
    application_id: &str,
    version: &str,
    receipt: &str,
) -> Result<Data<GuiVersion>, ApiError> {
    api.execute_args_body(
        "src/components/developer/tabs/GuiTab.tsx.GuiTab.publish#5",
        &json!({"application":{"id":application_id},"parsed":{"version":version},"receipt":receipt}),
        Target::Gateway,
        None,
    )?
    .json()
}
pub fn list_gui_versions_for_install(api: &AppApi, application_id: &str) -> Result<Data<Vec<GuiVersion>>, ApiError> {
    api.execute_args_body(
        "src/components/developer/tabs/GuiTab.tsx.GuiTab.install#1",
        &json!({"application":{"id":application_id}}),
        Target::Gateway,
        None,
    )?
    .json()
}
pub fn install_application(
    api: &AppApi,
    guild_id: &str,
    application_id: &str,
    version: &str,
    capabilities: &[AppCapability],
) -> Result<Data<AppsAPIInstallationsResponseDataItem>, ApiError> {
    api.execute_react(
        "src/components/developer/tabs/GuiTab.tsx.GuiTab.install#2",
        Request {
            bindings: &[("guildId", guild_id)],
            body: Some(RequestBody::Json(
                json!({"applicationId":application_id,"version":version,"approvedCapabilities":capabilities}),
            )),
            ..Default::default()
        },
    )?
    .json()
}
