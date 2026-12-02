use crate::app_api::react::Request;
use crate::app_api::{ApiError, AppApi};
use crate::rest::{apps::InstallationInfo, Data};

pub fn get_installation(
    api: &AppApi,
    guild_id: &str,
    installation_id: &str,
) -> Result<Data<InstallationInfo>, ApiError> {
    api.execute_react(
        "src/components/app/apps/AppBindingSettings.tsx.AppBindingSettings.show#1",
        Request {
            bindings: &[("guildId", guild_id), ("channel.app_installation_id", installation_id)],
            ..Default::default()
        },
    )?
    .json()
}
