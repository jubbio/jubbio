use crate::app_api::react::Request;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{apps::AppInboxRow, Ack, Data};

pub fn list_inbox(api: &AppApi) -> Result<Data<Vec<AppInboxRow>>, ApiError> {
    api.execute_react(
        "src/components/app/apps/AppNotificationInbox.tsx.AppNotificationInbox.show#1",
        Request::default(),
    )?
    .json()
}
pub fn mark_inbox_item_read(api: &AppApi, notification_id: &str) -> Result<Ack, ApiError> {
    api.execute_react(
        "src/components/app/apps/AppNotificationInbox.tsx.AppNotificationInbox.read#1",
        Request {
            bindings: &[("row.id", notification_id)],
            ..Default::default()
        },
    )?
    .json()
}
