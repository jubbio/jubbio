use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppsAPIVoiceTableResponse {
    #[serde(rename = "tableId", default, deserialize_with = "crate::rest::lenient::or_default")]
    pub table_id: AppsAPIVoiceTableResponseTableId,
    #[serde(rename = "roomId", default, deserialize_with = "crate::rest::lenient::string")]
    pub room_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub status: String,
    #[serde(rename = "canClose", default, deserialize_with = "crate::rest::lenient::bool")]
    pub can_close: bool,
}

/// One of: "chess-1", "okey-1", "okey101-1".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppsAPIVoiceTableResponseTableId {
    #[serde(rename = "chess-1")]
    Chess1,
    #[serde(rename = "okey-1")]
    Okey1,
    #[serde(rename = "okey101-1")]
    Okey1011,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

/// One of: "player", "spectator".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppsAPIJoinVoiceTableRole {
    #[serde(rename = "player")]
    Player,
    #[serde(rename = "spectator")]
    Spectator,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppsAPIJoinVoiceTableResponse {
    #[serde(rename = "roomId", default, deserialize_with = "crate::rest::lenient::string")]
    pub room_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub ticket: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub context: crate::rest::services::apps::protocol::AppContext,
    #[serde(rename = "canClose", default, deserialize_with = "crate::rest::lenient::bool")]
    pub can_close: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub transport: AppsAPIJoinVoiceTableResponseTransport,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppsAPIJoinVoiceTableResponseTransport {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub endpoint: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub ticket: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BuiltinApp {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub slug: BuiltinAppSlug,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(rename = "applicationId", default, deserialize_with = "crate::rest::lenient::string")]
    pub application_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub version: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub manifest: crate::rest::services::apps::protocol::AppManifest,
}

/// One of: "chess", "okey", "okey101".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BuiltinAppSlug {
    #[serde(rename = "chess")]
    Chess,
    #[serde(rename = "okey")]
    Okey,
    #[serde(rename = "okey101")]
    Okey101,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppsAPICatalogResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: Vec<AppsAPICatalogResponseDataItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppsAPICatalogResponseDataItem {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub version: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub provider: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub slug: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(rename = "applicationId", default, deserialize_with = "crate::rest::lenient::string")]
    pub application_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub manifest: AppsAPICatalogResponseDataItemManifest,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppsAPICatalogResponseDataItemManifest {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub capabilities: Vec<String>,
    #[serde(rename = "schemaVersion", default, deserialize_with = "crate::rest::lenient::int")]
    pub schema_version: i64,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub room: AppsAPICatalogResponseDataItemManifestRoom,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub backend: AppsAPICatalogResponseDataItemManifestBackend,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub version: String,
    #[serde(rename = "entryPoint", default, deserialize_with = "crate::rest::lenient::string")]
    pub entry_point: String,
    #[serde(
        rename = "networkOrigins",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub network_origins: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppsAPICatalogResponseDataItemManifestRoom {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub kind: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub spectators: bool,
    #[serde(rename = "maxParticipants", default, deserialize_with = "crate::rest::lenient::int")]
    pub max_participants: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppsAPICatalogResponseDataItemManifestBackend {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub mode: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub endpoint: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppLaunch {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub provider: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub context: crate::rest::services::apps::protocol::AppContext,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub manifest: crate::rest::services::apps::protocol::AppManifest,
    #[serde(rename = "entryUrl", default, deserialize_with = "crate::rest::lenient::string")]
    pub entry_url: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub ticket: String,
    #[serde(rename = "eventEndpoint", default, deserialize_with = "crate::rest::lenient::string")]
    pub event_endpoint: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppInstallation {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub application_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub version: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub capabilities: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub builtin_slug: Option<AppInstallationBuiltinSlug>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub application_name: Option<String>,
}

/// One of: "chess", "okey", "okey101".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppInstallationBuiltinSlug {
    #[serde(rename = "chess")]
    Chess,
    #[serde(rename = "okey")]
    Okey,
    #[serde(rename = "okey101")]
    Okey101,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppsAPIInstallationsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: Vec<AppsAPIInstallationsResponseDataItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppsAPIInstallationsResponseDataItem {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub application_name: String,
    #[serde(default, deserialize_with = "crate::rest::lenient::opt_string")]
    pub provider: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub application_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub version: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub capabilities: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub network_origins: Vec<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub installed_by: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub active: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(default, deserialize_with = "crate::rest::lenient::opt_string")]
    pub builtin_slug: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppsAPIVersionsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub version: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub manifest: crate::rest::services::apps::protocol::AppManifest,
}

/// `GET /api/v1/apps/voice/{guildId}/{channelId}/table`
pub fn voice_table(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
) -> Result<crate::rest::Data<Option<AppsAPIVoiceTableResponse>>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    let response = api.execute_args_body("apps.appsAPI.voiceTable#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/apps/voice/{guildId}/{channelId}/tables/{tableId}/join`
pub fn join_voice_table(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    table_id: &str,
    role: &AppsAPIJoinVoiceTableRole,
    room_id: Option<&str>,
) -> Result<crate::rest::Data<AppsAPIJoinVoiceTableResponse>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    args.insert("tableId".into(), to_json(&table_id));
    args.insert("role".into(), to_json(&role));
    if let Some(value) = room_id {
        args.insert("roomId".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "apps.appsAPI.joinVoiceTable#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/apps/catalog`
pub fn catalog(api: &AppApi) -> Result<AppsAPICatalogResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("apps.appsAPI.catalog#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/apps/channels/{guildId}/{channelId}/launch`
pub fn launch(
    api: &AppApi,
    guild_id: &str,
    channel_id: &str,
    room_id: Option<&str>,
) -> Result<crate::rest::Data<AppLaunch>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("channelId".into(), to_json(&channel_id));
    if let Some(value) = room_id {
        args.insert("roomId".into(), to_json(&value));
    }
    // The body of `launch` is made of expressions the web evaluates in the page: the language, the theme and the
    // optional room (`...(roomId ? { roomId } : {})`).
    let language = crate::i18n::language().split('-').next().unwrap_or("tr").to_owned();
    args.insert("(i18n.language || navigator.language).split('-')[0]".into(), to_json(&language));
    let theme = if jubbio_ui::theme::Theme::kind() == jubbio_ui::theme::ThemeKind::Light { "light" } else { "dark" };
    args.insert("document.documentElement.classList.contains('dark') ? 'dark' : 'light'".into(), to_json(&theme));
    args.insert(
        "roomId ? { roomId } : {}".into(),
        room_id.map_or_else(|| serde_json::json!({}), |room| serde_json::json!({ "roomId": room })),
    );
    let response = api.execute_args_body("apps.appsAPI.launch#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/apps/guilds/{guildId}/installations`
pub fn installations(api: &AppApi, guild_id: &str) -> Result<AppsAPIInstallationsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    let response = api.execute_args_body(
        "apps.appsAPI.installations#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/apps/applications/{applicationId}/versions`
pub fn versions(
    api: &AppApi,
    application_id: &str,
) -> Result<crate::rest::Data<Vec<AppsAPIVersionsResponse>>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("applicationId".into(), to_json(&application_id));
    let response = api.execute_args_body("apps.appsAPI.versions#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/apps/guilds/{guildId}/installations`
pub fn install(
    api: &AppApi,
    guild_id: &str,
    application_id: &str,
    version: &str,
    approved_capabilities: &[String],
) -> Result<crate::rest::Data<AppsAPIInstallationsResponseDataItem>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("guildId".into(), to_json(&guild_id));
    args.insert("applicationId".into(), to_json(&application_id));
    args.insert("version".into(), to_json(&version));
    args.insert("approvedCapabilities".into(), to_json(&approved_capabilities));
    let response = api.execute_args_body("apps.appsAPI.install#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `POST /api/v1/apps/{path}`
/// Which application route is called depends on `path`, so the answer type is the caller's `T` (the platform wraps it as `{ success, data }`; the web client unwraps `data`).
pub fn scoped_app_request<T: serde::de::DeserializeOwned>(
    api: &AppApi,
    app_base: &str,
    ticket: &str,
    path: &str,
    ticket_2: &str,
    params: &serde_json::Value,
    method: Option<&str>,
    keepalive: Option<bool>,
) -> Result<T, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("path".into(), to_json(&path));
    args.insert("ticket".into(), to_json(&ticket_2));
    args.insert("params".into(), to_json(&params));
    if let Some(value) = method {
        args.insert("method".into(), to_json(&value));
    }
    if let Some(value) = keepalive {
        args.insert("keepalive".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "apps.scopedAppRequest#1",
        &Value::Object(args),
        Target::ScopedApp { base: app_base, ticket },
        None,
    )?;
    response.json()
}

/// `GET /apps/guilds/:guildId/installations/:id` (`installationInfo`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstallationInfo {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub application_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub version: String,
}

/// A row of `application_gui_versions` as the GUI service returns it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GuiVersion {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub application_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub version: String,
    pub manifest: crate::rest::services::apps::protocol::AppManifest,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub manifest_hash: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub bundle_hash: String,
    /// The uploaded files; null until the asset receipt is confirmed.
    pub bundle_files: Option<Vec<GuiBundleFile>>,
    /// `draft`, `published` or `revoked`.
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub status: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_by: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(default, deserialize_with = "crate::rest::lenient::opt_string")]
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GuiBundleFile {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub path: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub sha256: String,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub bytes: i64,
}

/// `POST /apps/applications/:id/backend-keys`: the secret is shown once, as `japp_<id>.<secret>`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BackendKey {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub token: String,
}

/// `PUT /apps/assets/:applicationId/:version?path=`: the stored file.
pub type AssetStored = GuiBundleFile;

/// `POST /apps/assets/:applicationId/:version/receipt`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AssetReceipt {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub receipt: String,
}

/// A notification of the application inbox (`platform-service.js inbox`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppInboxRow {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub application_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub guild_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub channel_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub title: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub body: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub created_at: String,
    #[serde(default, deserialize_with = "crate::rest::lenient::opt_string")]
    pub displayed_at: Option<String>,
    #[serde(default, deserialize_with = "crate::rest::lenient::opt_string")]
    pub read_at: Option<String>,
}

/// `GET /apps/inbox?include_read=true`: a page with the cursor of the next one ('' at the end).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppInboxPage {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub notifications: Vec<AppInboxRow>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub next_cursor: String,
}
