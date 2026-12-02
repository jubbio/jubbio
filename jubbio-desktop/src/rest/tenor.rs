use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `GET /api/v1/gif/featured`
pub fn get_featured_gifs(
    api: &AppApi,
    limit: Option<i64>,
    pos: Option<&str>,
) -> Result<crate::rest::types::tenor::TenorFeaturedResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = limit {
        args.insert("limit".into(), to_json(&value));
    }
    if let Some(value) = pos {
        args.insert("pos".into(), to_json(&value));
    }
    let response = api.execute_args_body("tenor.getFeaturedGifs#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/gif/search`
pub fn search_gifs(
    api: &AppApi,
    query: &str,
    limit: Option<i64>,
    pos: Option<&str>,
) -> Result<crate::rest::types::tenor::TenorSearchResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("query".into(), to_json(&query));
    if let Some(value) = limit {
        args.insert("limit".into(), to_json(&value));
    }
    if let Some(value) = pos {
        args.insert("pos".into(), to_json(&value));
    }
    let response = api.execute_args_body("tenor.searchGifs#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/gif/autocomplete`
pub fn get_autocomplete_suggestions(
    api: &AppApi,
    query: &str,
    limit: Option<i64>,
) -> Result<crate::rest::types::tenor::TenorAutocompleteResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("query".into(), to_json(&query));
    if let Some(value) = limit {
        args.insert("limit".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "tenor.getAutocompleteSuggestions#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/gif/search_suggestions`
pub fn get_search_suggestions(
    api: &AppApi,
    query: &str,
    limit: Option<i64>,
) -> Result<crate::rest::types::tenor::TenorSearchSuggestionsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("query".into(), to_json(&query));
    if let Some(value) = limit {
        args.insert("limit".into(), to_json(&value));
    }
    let response = api.execute_args_body(
        "tenor.getSearchSuggestions#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /api/v1/gif/categories`
pub fn get_categories(api: &AppApi) -> Result<crate::rest::types::tenor::TenorCategoriesResponse, ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body("tenor.getCategories#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/gif/trending_terms`
pub fn get_trending_terms(
    api: &AppApi,
    limit: Option<i64>,
) -> Result<crate::rest::types::tenor::TenorTrendingTermsResponse, ApiError> {
    let mut args = serde_json::Map::new();
    if let Some(value) = limit {
        args.insert("limit".into(), to_json(&value));
    }
    let response = api.execute_args_body("tenor.getTrendingTerms#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}

/// `GET /api/v1/gif/registershare`
/// community-service proxies Tenor and streams its answer back; Tenor answers an empty object, so `Ack` (all fields default) is enough.
pub fn register_share(api: &AppApi, gif_id: &str, query: Option<&str>) -> Result<crate::rest::Ack, ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("gifId".into(), to_json(&gif_id));
    if let Some(value) = query {
        args.insert("query".into(), to_json(&value));
    }
    let response = api.execute_args_body("tenor.registerShare#1", &Value::Object(args), Target::Gateway, None)?;
    response.json()
}
