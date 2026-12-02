use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// oauth2.controller.js showAuthorizationPage/authorizeApplication. Identity and
/// permission strings stay strings, including permission masks above 2^53.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AuthorizationParameters {
    pub client_id: String,
    pub scope: String,
    pub permissions: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redirect_uri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code_challenge: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code_challenge_method: Option<String>,
}

fn arguments(parameters: &AuthorizationParameters) -> Value {
    serde_json::json!({"clientId": parameters.client_id, "scope": parameters.scope,
        "permissions": parameters.permissions, "redirectUri": parameters.redirect_uri,
        "state": parameters.state, "selectedServerId": parameters.guild_id,
        "responseType": parameters.response_type, "codeChallenge": parameters.code_challenge,
        "codeChallengeMethod": parameters.code_challenge_method})
}

/// `GET /api/v1/oauth2/authorize?{params.toString()}`
pub fn get_authorization_request(
    api: &AppApi,
    parameters: &AuthorizationParameters,
) -> Result<AuthorizationRequest, ApiError> {
    let mut query = vec![("client_id", parameters.client_id.as_str())];
    for (key, value) in [
        ("redirect_uri", parameters.redirect_uri.as_deref()),
        ("scope", Some(parameters.scope.as_str())),
        ("state", parameters.state.as_deref()),
        (
            "permissions",
            Some(parameters.permissions.as_str()).filter(|value| *value != "0"),
        ),
        ("response_type", parameters.response_type.as_deref()),
        ("code_challenge", parameters.code_challenge.as_deref()),
        ("code_challenge_method", parameters.code_challenge_method.as_deref()),
    ] {
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            query.push((key, value));
        }
    }
    let response = api.execute_react(
        "src/pages/OAuth2AuthorizePage.tsx.OAuth2AuthorizePage#1",
        crate::app_api::react::Request {
            bindings: &[("params.toString()", "")],
            query: Some(&query),
            ..Default::default()
        },
    )?;
    response.json()
}

/// `POST /api/v1/oauth2/authorize`
pub fn authorize_application(
    api: &AppApi,
    parameters: &AuthorizationParameters,
) -> Result<crate::rest::developer::OAuth2AuthorizeResponse, ApiError> {
    let response = api.execute_args_body(
        "src/pages/OAuth2AuthorizePage.tsx.OAuth2AuthorizePage#2",
        &arguments(parameters),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /api/v1/oauth2/authorize`
pub fn deny_authorization(
    api: &AppApi,
    parameters: &AuthorizationParameters,
) -> Result<crate::rest::developer::OAuth2AuthorizeResponse, ApiError> {
    let response = api.execute_args_body(
        "src/pages/OAuth2AuthorizePage.tsx.OAuth2AuthorizePage#3",
        &arguments(parameters),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `GET /oauth2/authorize` (`showAuthorizationPage`): what the consent screen shows.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthorizationRequest {
    pub application: AuthorizationApplication,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub redirect_uri: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub scope: String,
    #[serde(rename = "scopeInfo", deserialize_with = "crate::rest::lenient::or_default")]
    pub scope_info: Vec<ScopeInfoItem>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub state: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub permissions: String,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub guild_id: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub authorization_url: String,
    #[serde(deserialize_with = "crate::rest::lenient::or_default")]
    pub already_granted_scopes: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuthorizationApplication {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub description: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::opt_string")]
    pub avatar_url: Option<String>,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub owner_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ScopeInfoItem {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub scope: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub name: String,
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub description: String,
}
