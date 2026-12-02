use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionState {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub balance: i64,
    #[serde(rename = "inDebt", default, deserialize_with = "crate::rest::lenient::bool")]
    pub in_debt: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub nexus: bool,
    #[serde(rename = "needsStarter", default, deserialize_with = "crate::rest::lenient::bool")]
    pub needs_starter: bool,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub characters: Vec<CompanionCharacter>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub items: CompanionStateItems,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub appearance: Option<CompanionAppearance>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily: Option<CompanionStateDaily>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionCharacter {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub id: crate::rest::components::app::server::social::room_model::ItemCharacterId,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub name: Option<String>,
    #[serde(rename = "growthXp", default, deserialize_with = "crate::rest::lenient::int")]
    pub growth_xp: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub stage: ItemCharacterStage,
    #[serde(rename = "isStarter", default, deserialize_with = "crate::rest::lenient::bool")]
    pub is_starter: bool,
    #[serde(
        rename = "lastFedAt",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub last_fed_at: Option<String>,
    #[serde(rename = "unlockedAt", default, deserialize_with = "crate::rest::lenient::string")]
    pub unlocked_at: String,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub hungry: bool,
}

/// One of: "baby", "adult".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ItemCharacterStage {
    #[serde(rename = "baby")]
    Baby,
    #[serde(rename = "adult")]
    Adult,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionStateItems {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub owned: Vec<String>,
    #[serde(
        rename = "nexusPerks",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub nexus_perks: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionAppearance {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub character: crate::rest::components::app::server::social::room_model::ItemCharacterId,
    pub outfits: crate::rest::components::app::characters::wardrobe::Wardrobe,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub palette: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub face: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub version: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionCatalog {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub characters: Vec<CatalogCharacter>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub items: Vec<CompanionCatalogItems>,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub growth: CompanionCatalogGrowth,
    #[serde(
        rename = "nexusDiscountPercent",
        default,
        deserialize_with = "crate::rest::lenient::float"
    )]
    pub nexus_discount_percent: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily: Option<CompanionCatalogDaily>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CatalogCharacter {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub id: crate::rest::components::app::server::social::room_model::ItemCharacterId,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(
        rename = "purchasePrice",
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_float"
    )]
    pub purchase_price: Option<f64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub discount: Option<i64>,
    #[serde(rename = "unlockPrice", default, deserialize_with = "crate::rest::lenient::float")]
    pub unlock_price: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionCatalogItems {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub kind: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub slot: String,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub price: f64,
    #[serde(rename = "purchasePrice", default, deserialize_with = "crate::rest::lenient::float")]
    pub purchase_price: f64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub discount: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub access: CompanionCatalogItemsAccess,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub characters: Option<Vec<crate::rest::components::app::server::social::room_model::ItemCharacterId>>,
}

/// One of: "jubit", "nexus_jubit", "nexus_perk".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CompanionCatalogItemsAccess {
    #[serde(rename = "jubit")]
    Jubit,
    #[serde(rename = "nexus_jubit")]
    NexusJubit,
    #[serde(rename = "nexus_perk")]
    NexusPerk,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionCatalogGrowth {
    #[serde(rename = "adultXp", default, deserialize_with = "crate::rest::lenient::int")]
    pub adult_xp: i64,
    #[serde(rename = "xpPerJubit", default, deserialize_with = "crate::rest::lenient::int")]
    pub xp_per_jubit: i64,
    #[serde(rename = "hungryAfterHours", default, deserialize_with = "crate::rest::lenient::int")]
    pub hungry_after_hours: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GetCompanionSnapshotResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub companion: CompanionState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog: Option<CompanionCatalog>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub catalog_version: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub success: Option<bool>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionStateDaily {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub available: bool,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub streak: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub reward: CompanionStateDailyReward,
    #[serde(rename = "nextResetAt", default)]
    pub next_reset_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionStateDailyReward {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub base: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub streak: i64,
    #[serde(rename = "streakBonus", default, deserialize_with = "crate::rest::lenient::int")]
    pub streak_bonus: i64,
    #[serde(rename = "nexusBonus", default, deserialize_with = "crate::rest::lenient::int")]
    pub nexus_bonus: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionCatalogDaily {
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub base: i64,
    #[serde(rename = "nexusBonus", default, deserialize_with = "crate::rest::lenient::int")]
    pub nexus_bonus: i64,
    #[serde(
        rename = "streakTiers",
        default,
        deserialize_with = "crate::rest::lenient::or_default"
    )]
    pub streak_tiers: Vec<serde_json::Value>,
    #[serde(rename = "timeZone", default, deserialize_with = "crate::rest::lenient::string")]
    pub time_zone: String,
    #[serde(rename = "utcOffset", default, deserialize_with = "crate::rest::lenient::string")]
    pub utc_offset: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UnlockResult {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub character: crate::rest::components::app::server::social::room_model::ItemCharacterId,
    #[serde(rename = "alreadyOwned", default, deserialize_with = "crate::rest::lenient::bool")]
    pub already_owned: bool,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub price: f64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub discount: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub balance: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FeedResult {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub character: crate::rest::components::app::server::social::room_model::ItemCharacterId,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub fed: i64,
    #[serde(rename = "gainedXp", default, deserialize_with = "crate::rest::lenient::int")]
    pub gained_xp: i64,
    #[serde(rename = "growthXp", default, deserialize_with = "crate::rest::lenient::int")]
    pub growth_xp: i64,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub stage: ItemCharacterStage,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub balance: i64,
    #[serde(rename = "becameAdult", default, deserialize_with = "crate::rest::lenient::bool")]
    pub became_adult: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_bool"
    )]
    pub replayed: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BuyCompanionItemResponse {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub item: String,
    #[serde(rename = "alreadyOwned", default, deserialize_with = "crate::rest::lenient::bool")]
    pub already_owned: bool,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub price: f64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub discount: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub balance: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PublicCompanionAppearance {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub character: crate::rest::components::app::server::social::room_model::ItemCharacterId,
    pub outfits: crate::rest::components::app::characters::wardrobe::Wardrobe,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub palette: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub face: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub version: i64,
    #[serde(deserialize_with = "crate::rest::lenient::float")]
    pub size: f64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub hungry: bool,
}

/// `GET /api/v1/auth/me/companion`
pub fn get_companion(api: &AppApi) -> Result<CompanionState, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("companion.getCompanion#1", &Value::Object(args), Target::Gateway, None)?;
    response.json::<CompanionResponse>().map(|response| response.companion)
}

/// `GET /api/v1/auth/me/companion/catalog`
pub fn get_companion_catalog(api: &AppApi) -> Result<CompanionCatalog, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "companion.getCompanionCatalog#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response
        .json::<CompanionCatalogResponse>()
        .map(|response| response.catalog)
}

/// `GET /api/v1/auth/me/companion`
pub fn get_companion_snapshot(api: &AppApi) -> Result<GetCompanionSnapshotResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "companion.getCompanionSnapshot#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/me/companion/characters/{id}/select-starter`
pub fn select_starter_character(
    api: &AppApi,
    id: &crate::rest::components::app::server::social::room_model::ItemCharacterId,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    let response = api.execute_args_body(
        "companion.selectStarterCharacter#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `POST /api/v1/auth/me/companion/characters/{id}/unlock`
pub fn unlock_character(
    api: &AppApi,
    id: &crate::rest::components::app::server::social::room_model::ItemCharacterId,
    expected_price: Option<f64>,
) -> Result<UnlockResult, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    if let Some(value) = expected_price {
        args.insert("expectedPrice".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "companion.unlockCharacter#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/me/companion/characters/{id}/feed`
pub fn feed_character(
    api: &AppApi,
    id: &crate::rest::components::app::server::social::room_model::ItemCharacterId,
    amount: f64,
    request_id: &str,
) -> Result<FeedResult, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    args.insert("amount".into(), to_json(&amount));
    args.insert("requestId".into(), to_json(&request_id));
    let response = api.execute_args_body("companion.feedCharacter#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `PUT /api/v1/auth/me/companion/appearance`
pub fn save_companion_appearance(
    api: &AppApi,
    character: &crate::rest::components::app::server::social::room_model::ItemCharacterId,
    outfits: &crate::rest::components::app::characters::wardrobe::Wardrobe,
) -> Result<CompanionAppearance, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("character".into(), to_json(&character));
    args.insert("outfits".into(), to_json(&outfits));
    let response = api.execute_args_body(
        "companion.saveCompanionAppearance#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response
        .json::<CompanionAppearanceSaved>()
        .map(|response| response.appearance)
}

/// `POST /api/v1/auth/me/companion/items/{id}/buy`
pub fn buy_companion_item(
    api: &AppApi,
    id: &str,
    expected_price: Option<f64>,
) -> Result<BuyCompanionItemResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    if let Some(value) = expected_price {
        args.insert("expectedPrice".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "companion.buyCompanionItem#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/auth/users/{userId}/appearance`
pub fn get_public_companion_appearance(
    api: &AppApi,
    user_id: &str,
) -> Result<Option<PublicCompanionAppearance>, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("userId".into(), to_json(&user_id));
    let response = api.execute_args_body(
        "companion.getPublicCompanionAppearance#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response
        .json::<PublicAppearanceResponse>()
        .map(|response| response.appearance)
}

/// `PATCH /api/v1/auth/me/companion/characters/{id}/name`
pub fn rename_companion_character(
    api: &AppApi,
    id: &crate::rest::components::app::server::social::room_model::ItemCharacterId,
    name: Option<&str>,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("id".into(), to_json(&id));
    args.insert("name".into(), to_json(&name));
    let response = api.execute_args_body(
        "companion.renameCompanionCharacter#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `companion.controller.js saveAppearance`: `sendSuccess(..., { appearance })`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CompanionAppearanceSaved {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub success: bool,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub message: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub appearance: CompanionAppearance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionResponse {
    pub success: bool,
    pub message: String,
    pub companion: CompanionState,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompanionCatalogResponse {
    pub success: bool,
    pub message: String,
    pub catalog: CompanionCatalog,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicAppearanceResponse {
    pub success: bool,
    pub message: String,
    pub appearance: Option<PublicCompanionAppearance>,
}
