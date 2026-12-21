//! Dialog targets of the server context menu. Each open instance has its own response scope.
pub(crate) mod applications;
mod fuel;
mod fuel_pack;
mod invite;
use gpui::{div, prelude::*};
use crate::home::HomeView;
use gpui::{AnyElement, Context};

#[derive(Default)]
pub(crate) struct State {
    pub(super) leave_confirm: Option<String>,
    pub(super) leaving: std::collections::HashSet<String>,
    serial: u64,
    modal: Option<Modal>,
    /// `FuelPackModal`, over the fuel page.
    pack: Option<fuel_pack::Pack>,
}
enum Modal {
    Invite(invite::Invite),
    Fuel(fuel::Fuel),
}

impl HomeView {
    pub(crate) fn close_guild_action(&mut self, cx: &mut Context<Self>) {
        self.guild_actions.serial = self.guild_actions.serial.wrapping_add(1);
        let fuel = matches!(self.guild_actions.modal, Some(Modal::Fuel(_)));
        self.guild_actions.modal = None;
        if fuel { self.reload_server_tag(cx); }
        self.guild_actions.pack = None;
        self.close_guild_invite_options();
        cx.notify();
    }
    pub(super) fn close_guild_action_for(&mut self, guild: &str, cx: &mut Context<Self>) {
        let matches = match self.guild_actions.modal.as_ref() {
            Some(Modal::Invite(state)) => state.guild == guild,
            Some(Modal::Fuel(state)) => state.guild == guild,
            None => false,
        };
        if matches {
            self.close_guild_action(cx);
        }
    }

    pub(crate) fn guild_actions_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.guild_actions.leave_confirm.is_some() {
            return self.leave_server_dialog(cx);
        }
        match self.guild_actions.modal.as_ref()? {
            Modal::Invite(state) => {
                if !self.resolved_guild_access(&state.guild).can_invite() {
                    self.close_guild_action(cx);
                    return None;
                }
                Some(self.guild_invite_view(cx))
            }
            Modal::Fuel(state) => {
                if !self
                    .data()
                    .is_some_and(|d| d.guilds.iter().any(|g| g.id == state.guild))
                {
                    self.close_guild_action(cx);
                    return None;
                }
                let page = self.guild_fuel_view(cx);
                let pack = self.fuel_pack_dialog(cx);
                Some(div().absolute().inset_0().child(page).children(pack).into_any_element())
            }
        }
    }
}
