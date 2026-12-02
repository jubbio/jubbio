use crate::app_api::react::Target;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{flatten, to_json};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One of: "home_v1", "server_v1".
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TourIdKind {
    #[serde(rename = "home_v1")]
    HomeV1,
    #[serde(rename = "server_v1")]
    ServerV1,
    /// A value this client does not know.
    #[default]
    #[serde(other)]
    Other,
}

pub type TourId = TourIdKind;

/// `PATCH /api/v1/auth/me/settings`
pub fn complete_tour(
    api: &AppApi,
    tour_id: &serde_json::Value,
    current: Option<&serde_json::Value>,
    completed_at: Option<&serde_json::Value>,
) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    args.insert("tourId".into(), to_json(&tour_id));
    if let Some(value) = current {
        args.insert("current".into(), value.clone());
    }
    if let Some(value) = completed_at {
        args.insert("completedAt".into(), value.clone());
    }
    let response = api.execute_args_body(
        "src/components/app/tour/tourService.ts.completeTour#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}

/// `PATCH /api/v1/auth/me/settings`
pub fn reset_all_tours(api: &AppApi) -> Result<(), ApiError> {
    let mut args = serde_json::Map::new();
    let response = api.execute_args_body(
        "src/components/app/tour/tourService.ts.resetAllTours#1",
        &Value::Object(args),
        Target::Gateway,
        None,
    )?;
    response.json::<serde_json::Value>().map(|_| ())
}
