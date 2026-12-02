use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `POST /api/v1/auth/google/exchange`
pub fn exchange_google_code(
    api: &AppApi,
    args0: &serde_json::Value,
    result: Option<&serde_json::Value>,
    start_result: Option<&serde_json::Value>,
) -> Result<GoogleCodeExchange, ApiError> {
    let mut args = serde_json::Map::new();
    flatten(&mut args, args0);
    if let Some(value) = result {
        args.insert("result".into(), value.clone());
    }
    if let Some(value) = start_result {
        args.insert("startResult".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/components/auth/GoogleSignInButton.tsx.ElectronGoogleButton#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json()
}

/// `POST /auth/google/exchange`: the loopback code exchange answers the Google id token.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GoogleCodeExchange {
    #[serde(deserialize_with = "crate::rest::lenient::string")]
    pub id_token: String,
}
