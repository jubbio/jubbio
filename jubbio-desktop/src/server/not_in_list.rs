//! `NotInListBar.tsx`: above a channel the member opened but did not choose for their own list, one click adds it to the list.
use super::sidebar::{contains_id, customized};
use super::*;
use crate::i18n::tr;
use crate::theme::{alpha, Theme};
use crate::rest::onboarding::{self, RespondOnboardingData};
use gpui::{div, px, AnyElement, Context, FontWeight, SharedString};

/// `onboardingChannelVisible` without an open channel: is the channel on the member's own list?
fn on_list(summary: &Value, id: &str) -> bool {
    if summary["enabled"] != true {
        return !contains_id(&summary["hidden_channel_ids"], id);
    }
    !customized(summary) || contains_id(&summary["channel_ids"], id)
}

impl HomeView {
    /// The bar, or nothing: only for a customized list, while "show all" is off, for a channel that is neither a guide resource nor on the list.
    pub(crate) fn not_in_list_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.server.as_ref()?;
        let channel = state.channel.clone()?;
        let guild = self.data()?.guilds.get(state.guild)?.id.clone();
        if state.sidebar_show_all_channels {
            return None;
        }
        let summary = self.stores.onboarding.get(&guild)?;
        if !customized(summary) {
            return None;
        }
        if summary["guide_enabled"] == true && contains_id(&summary["resource_channel_ids"], &channel) {
            return None;
        }
        if on_list(summary, &channel) {
            return None;
        }
        let busy = self.not_in_list_busy;
        Some(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .px(px(16.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(Theme::border_default())
                .bg(Theme::surface_overlay())
                .text_size(px(14.0))
                .text_color(Theme::text_secondary())
                .child(div().min_w_0().truncate().child(tr("orientation.notInList")))
                .child(
                    div()
                        .id("not-in-list-add")
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(6.0))
                        .bg(Theme::accent_primary())
                        .text_color(Theme::on_accent_button())
                        .text_size(px(13.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .when(busy, |d| d.opacity(0.6))
                        .when(!busy, |d| d.cursor_pointer().hover(|s| s.bg(alpha(Theme::accent_primary(), 0.9))))
                        .child(crate::ui::icon("icons/solar-add-circle-bold.svg", 16.0, Theme::on_accent_button()))
                        .child(SharedString::from(tr("orientation.addToList")))
                        .on_click(cx.listener(move |this, _, _, cx| this.not_in_list_follow(guild.clone(), channel.clone(), cx))),
                )
                .into_any_element(),
        )
    }

    /// `followChannels(guild, [channel], true)`: the channel leaves the hidden ones and joins the chosen ones.
    fn not_in_list_follow(&mut self, guild: String, channel: String, cx: &mut Context<Self>) {
        if self.not_in_list_busy {
            return;
        }
        let Some(summary) = self.stores.onboarding.get(&guild) else { return };
        let enabled = summary["enabled"] == true;
        let hidden_now: Vec<String> = summary["hidden_channel_ids"].as_array().into_iter().flatten().filter_map(crate::wire::id).collect();
        self.not_in_list_busy = true;
        cx.notify();
        let known = self.stores.onboarding_details.get(&guild).cloned();
        let (target, followed) = (guild.clone(), channel.clone());
        self.run_in_background(
            move |api| {
                if !enabled {
                    let hidden: Vec<String> = hidden_now.into_iter().filter(|id| *id != followed).collect();
                    return onboarding::save_channel_prefs(&api, &target, &hidden).map(|row| onboarding::OnboardingState {
                        hidden_channel_ids: Some(row.hidden_channel_ids),
                        ..Default::default()
                    });
                }
                let data = match known {
                    Some(data) => data,
                    None => onboarding::get_onboarding(&api, &target)?,
                };
                let mut custom: Vec<String> = data.state.custom_channel_ids.clone().unwrap_or_default().into_iter().filter(|id| *id != followed).collect();
                let hidden: Vec<String> = data.state.hidden_channel_ids.clone().unwrap_or_default().into_iter().filter(|id| *id != followed).collect();
                custom.push(followed.clone());
                let payload = RespondOnboardingData {
                    hidden_channel_ids: Some(hidden),
                    member_revision: data.state.revision,
                    version: data.version,
                    answers: data.state.answers.clone(),
                    channel_ids: custom,
                    completed_task_ids: data.state.completed_task_ids.clone(),
                    complete: false,
                };
                onboarding::respond_onboarding(&api, &target, &payload).map(|row| row.state)
            },
            move |this, result, cx| {
                this.not_in_list_busy = false;
                match result {
                    Ok(row) => {
                        let summary = this.stores.onboarding.entry(guild.clone()).or_insert_with(|| serde_json::json!({}));
                        summary["hidden_channel_ids"] = serde_json::json!(row.hidden_channel_ids);
                        if enabled {
                            summary["channel_ids"] = serde_json::json!(row.channel_ids);
                            summary["customized"] = serde_json::json!(row.customized);
                            summary["completed_at"] = serde_json::json!(row.completed_at);
                            if let Some(details) = this.stores.onboarding_details.get_mut(&guild) {
                                if row.revision >= details.state.revision {
                                    details.state = row;
                                }
                            }
                        }
                        this.channel_sync.mark_stale(&guild);
                        if let Some(index) = this.server.as_ref().map(|s| s.guild).filter(|_| this.channel_sidebar_guild().as_deref() == Some(guild.as_str())) {
                            this.show_guild_channels(index, crate::guild_channels::Trigger::Event { revalidate: true }, cx);
                        }
                    }
                    Err(error) => {
                        let text = if error.message.trim().is_empty() { tr("orientation.saveFailed").to_owned() } else { error.message.clone() };
                        this.toast(crate::auth::ToastKind::Error, &text, "", cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
}
