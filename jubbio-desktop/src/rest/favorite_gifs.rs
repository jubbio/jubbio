use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FavoriteGifsResponse {
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub data: Vec<FavoriteGif>,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub page: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub per_page: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total: i64,
    #[serde(deserialize_with = "crate::rest::lenient::int")]
    pub total_pages: i64,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_next: bool,
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub has_prev: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FavoriteGif {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub gif_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub gif_url: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub preview_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub title: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub width: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub height: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AddFavoriteGifPayload {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub gif_id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub gif_url: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub preview_url: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_string"
    )]
    pub title: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub width: Option<i64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::rest::lenient::opt_int"
    )]
    pub height: Option<i64>,
}

/// `GET /api/v1/auth/me/favorite-gifs`
pub fn get_favorite_gifs(
    api: &AppApi,
    page: Option<i64>,
    per_page: Option<i64>,
) -> Result<FavoriteGifsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = page {
        args.insert("page".into(), to_json(&value));
    }
    if let Some(value) = per_page {
        args.insert("perPage".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "favoriteGifs.getFavoriteGifs#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/auth/me/favorite-gifs`
pub fn add_favorite_gif(api: &AppApi, payload: &AddFavoriteGifPayload) -> Result<FavoriteGif, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("payload".into(), to_json(&payload));
    let response = api.execute_args_body(
        "favoriteGifs.addFavoriteGif#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `DELETE /api/v1/auth/me/favorite-gifs/{gifId}`
pub fn remove_favorite_gif(api: &AppApi, gif_id: &str) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("gifId".into(), to_json(&gif_id));
    let response = api.execute_args_body(
        "favoriteGifs.removeFavoriteGif#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `GET /api/v1/auth/me/favorite-gifs/{gifId}/status`
pub fn check_favorite_gif(api: &AppApi, gif_id: &str) -> Result<FavoriteGifStatus, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("gifId".into(), to_json(&gif_id));
    let response = api.execute_args_body(
        "favoriteGifs.checkFavoriteGif#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /auth/me/favorite-gifs/:gifId/status`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FavoriteGifStatus {
    #[serde(deserialize_with = "crate::rest::lenient::bool")]
    pub favorited: bool,
}
