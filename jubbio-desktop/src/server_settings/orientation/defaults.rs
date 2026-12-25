//! `DefaultChannels.tsx`: the default-channel picker, grouped by category, with the summary beside it.
use super::*;
use crate::i18n::tr;
use crate::ui::{SimpleTooltip as _, SwitchSize};

const CHATTABLE: i64 = (crate::permissions::VIEW_CHANNEL | crate::chat::message_policy::SEND_MESSAGES) as i64;

fn type_icon(kind: &str) -> &'static str {
    match kind {
        "stage" | "announcement" => crate::server::channel_type_icon(kind),
        "voice" => "icons/solar-volume-loud-bold-duotone.svg",
        "forum" => "icons/solar-chat-round-dots-bold-duotone.svg",
        "url" => crate::url_channel::ICON,
        "rules" => "icons/solar-checklist-minimalistic-bold-duotone.svg",
        _ => "icons/solar-hashtag-linear.svg",
    }
}

impl HomeView {
    pub(super) fn orientation_default_channels(&mut self, c: &OnboardingConfig, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(guild) = self.server_settings.as_ref().map(|s| s.guild_id.clone()) else { return div().into_any_element() };
        let busy = self.ss_orientation_saving();
        let search_input = match self.server_settings.as_ref().and_then(|s| s.orientation.as_ref()).and_then(|o| o.inputs.get("channel-search")).cloned() {
            Some(input) => input,
            None => {
                let input = self.ss_orientation_input("channel-search".into(), "", 100, false, |_, _| {}, cx);
                input.update(cx, |i, cx| i.set_placeholder(tr("orientation.search"), cx));
                input
            }
        };
        let term = search_input.read(cx).text().trim().to_lowercase();
        let categories = self.known_channels(&guild).unwrap_or_default();
        let o = self.server_settings.as_ref().unwrap().orientation.as_ref().unwrap();
        let blocks = o.blocks.clone();
        let opening = o.opening.clone();
        let default_role = o.roles.iter().find(|r| r.is_default).map(|r| r.id.clone());
        let can_manage = self.ss_orientation_allowed();
        let selected = c.default_channel_ids.clone();

        // counted channels: defaults, plus the pre-join answers' channels in the advanced mode
        let mut counted: Vec<String> = c.default_channel_ids.clone();
        if c.mode == 1 {
            for prompt in c.prompts.iter().filter(|p| p.in_onboarding) {
                for option in &prompt.options {
                    for id in &option.channel_ids {
                        if !counted.contains(id) {
                            counted.push(id.clone());
                        }
                    }
                }
            }
        }
        let chattable = blocks.as_ref().map(|b| counted.iter().filter(|id| !b.contains_key(*id)).count()).unwrap_or(0);
        let needed = 1usize;

        let search = div()
            .child(crate::ui::Field::new("ss-orientation-channel-search", &search_input).icon("icons/solar-magnifer-bold.svg").box_height(44.0));

        let mut groups = div().flex().flex_col().gap(px(20.0));
        let mut any = false;
        for category in &categories {
            let channels: Vec<_> = category
                .channels
                .iter()
                .filter(|ch| ch.channel_type != "category" && ch.name.to_lowercase().contains(&term))
                .collect();
            if channels.is_empty() {
                continue;
            }
            any = true;
            let ids: Vec<String> = channels.iter().map(|ch| ch.id.clone()).collect();
            let all = ids.iter().all(|id| selected.contains(id));
            let group_ids = ids.clone();
            let mut list = div()
                .rounded(px(10.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(Theme::surface_overlay())
                .flex()
                .flex_col();
            let count = channels.len();
            for (index, channel) in channels.iter().enumerate() {
                let id = channel.id.clone();
                let checked = selected.contains(&id);
                let reason = blocks.as_ref().and_then(|b| b.get(&id)).cloned();
                let locked = matches!(reason.as_deref(), Some("view" | "send"));
                let toggle_id = id.clone();
                let open_id = id.clone();
                let avatar = channel.avatar_url.as_deref().filter(|url| !url.is_empty());
                let tile: AnyElement = match avatar.and_then(|url| self.remote_picture(url, 64, Some(32.0), 4.0, cx)) {
                    Some(picture) => picture,
                    None => icon(type_icon(&channel.channel_type), 22.0, Theme::text_tertiary()).into_any_element(),
                };
                list = list.child(
                    div()
                        .id(SharedString::from(format!("ss-orientation-channel-{id}")))
                        .h(px(56.0))
                        .px(px(14.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .cursor_pointer()
                        .when(index + 1 != count, |d| d.border_b_1().border_color(Theme::border_subtle()))
                        .hover(|s| s.bg(Theme::surface_inset()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let id = toggle_id.clone();
                            this.ss_orientation_change(
                                move |c| {
                                    if c.default_channel_ids.contains(&id) {
                                        c.default_channel_ids.retain(|i| i != &id);
                                    } else {
                                        c.default_channel_ids.push(id);
                                    }
                                },
                                cx,
                            );
                        }))
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(4.0))
                                .overflow_hidden()
                                .when(avatar.is_some(), |tile| tile.bg(alpha(Theme::surface_inset(), 0.5)))
                                .child(tile),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(14.0))
                                        .line_height(px(20.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_primary())
                                        .child(SharedString::from(channel.name.clone())),
                                )
                                .children(channel.topic.clone().filter(|t| !t.is_empty()).map(|topic| {
                                    div()
                                        .mt(px(2.0))
                                        .truncate()
                                        .text_size(px(11.0))
                                        .line_height(px(14.0))
                                        .text_color(Theme::text_muted())
                                        .child(SharedString::from(topic))
                                })),
                        )
                        .when(locked && can_manage && default_role.is_some(), |d| {
                            let role = default_role.clone().unwrap_or_default();
                            let working = opening.as_deref() == Some(open_id.as_str());
                            let hint = reason.clone().unwrap_or_default();
                            d.child(
                                div()
                                    .id(SharedString::from(format!("ss-orientation-open-{open_id}")))
                                    .flex_none()
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(Theme::border_default())
                                    .bg(Theme::surface_inset())
                                    .text_size(px(12.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_secondary())
                                    .when(working, |d| d.opacity(0.5).cursor_not_allowed())
                                    .when(!working, |d| {
                                        d.cursor_pointer().hover(|s| s.text_color(Theme::text_primary()).border_color(Theme::border_strong()))
                                    })
                                    .simple_tooltip(SharedString::from(format!("ss-orientation-open-tip-{open_id}")), crate::i18n::tr_dynamic(&format!("orientation.notPublic_{hint}")))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.ss_orientation_open_channel(open_id.clone(), role.clone(), cx)
                                    }))
                                    .child(icon("icons/solar-lock-bold-duotone.svg", 16.0, Theme::text_secondary()))
                                    .child(tr("orientation.openChannel")),
                            )
                        })
                        .child(
                            div()
                                .size(px(18.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(5.0))
                                .border_1()
                                .when(checked, |d| d.border_color(Theme::accent_primary()).bg(Theme::accent_primary()))
                                .when(!checked, |d| d.border_color(Theme::border_strong()).bg(Theme::surface_inset()))
                                .children(checked.then(|| icon("icons/lucide-check.svg", 13.0, Theme::on_accent_button()))),
                        ),
                );
            }
            let toggle_group = group_ids.clone();
            groups = groups.child(
                div()
                    .child(
                        div()
                            .mb(px(10.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .line_height(px(18.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(if category.category_name.is_empty() { tr("orientation.uncategorized").to_owned() } else { category.category_name.clone() })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .text_size(px(12.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .child(tr("orientation.followCategory"))
                                    .child(Switch::new(SharedString::from(format!("ss-orientation-group-{}", category.category_id)), all).size(SwitchSize::Sm).disabled(busy).on_toggle(
                                        cx.listener(move |this, _, _, cx| {
                                            let ids = toggle_group.clone();
                                            this.ss_orientation_change(
                                                move |c| {
                                                    if ids.iter().all(|id| c.default_channel_ids.contains(id)) {
                                                        c.default_channel_ids.retain(|id| !ids.contains(id));
                                                    } else {
                                                        for id in ids {
                                                            if !c.default_channel_ids.contains(&id) {
                                                                c.default_channel_ids.push(id);
                                                            }
                                                        }
                                                    }
                                                },
                                                cx,
                                            );
                                        }),
                                    )),
                            ),
                    )
                    .child(list),
            );
        }

        // the summary beside the list
        let mut notes = div().flex().flex_col().gap(px(10.0)).text_size(px(12.0)).line_height(px(19.0));
        let ok = chattable >= needed;
        notes = notes
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .text_color(if ok { Theme::text_secondary() } else { Theme::text_muted() })
                    .child(div().mt(px(2.0)).flex_none().child(icon(
                        if ok { "icons/solar-check-circle-bold-duotone.svg" } else { "icons/solar-danger-circle-bold-duotone.svg" },
                        16.0,
                        if ok { Theme::text_secondary() } else { Theme::text_muted() },
                    )))
                    .child(div().flex_1().min_w_0().child(tr("orientation.needsChattable"))),
            )
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .text_color(Theme::text_muted())
                    .child(div().mt(px(2.0)).flex_none().child(icon("icons/solar-info-circle-bold-duotone.svg", 16.0, Theme::text_muted())))
                    .child(div().flex_1().min_w_0().child(tr("orientation.totalExplain"))),
            );
        let selected_rows: Vec<_> = selected
            .iter()
            .filter_map(|id| categories.iter().flat_map(|c| c.channels.iter()).find(|ch| &ch.id == id))
            .collect();
        let summary = div()
            .w(px(260.0))
            .flex_none()
            .p(px(16.0))
            .rounded(px(14.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_overlay())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .child(
                        div()
                            .text_color(Theme::text_secondary())
                            .child(crate::i18n::format("orientation.chattableCount", &[("count", &chattable.to_string())])),
                    )
                    .child(
                        div()
                            .text_color(Theme::text_muted())
                            .child(crate::i18n::format("orientation.totalCount", &[("count", &selected.len().to_string())])),
                    ),
            )
            .child(
                div()
                    .my(px(10.0))
                    .mb(px(14.0))
                    .h(px(3.0))
                    .rounded_full()
                    .bg(Theme::surface_inset())
                    .overflow_hidden()
                    .child(div().h_full().w(gpui::relative((chattable as f32 / needed as f32).min(1.0))).rounded_full().bg(Theme::text_tertiary())),
            )
            .child(notes)
            .when(!selected_rows.is_empty(), |d| {
                d.child(
                    div()
                        .mt(px(14.0))
                        .pt(px(12.0))
                        .border_t_1()
                        .border_color(Theme::border_default())
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .children(selected_rows.iter().map(|ch| {
                            div()
                                .px(px(4.0))
                                .py(px(6.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .text_size(px(13.0))
                                .text_color(Theme::text_secondary())
                                .child(icon(type_icon(&ch.channel_type), 16.0, Theme::text_secondary()))
                                .child(div().flex_1().min_w_0().truncate().child(SharedString::from(ch.name.clone())))
                        })),
                )
            });

        div()
            .flex()
            .items_start()
            .gap(px(20.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .child(search)
                    .child(if any {
                        groups.into_any_element()
                    } else {
                        div()
                            .py(px(32.0))
                            .text_center()
                            .text_size(px(14.0))
                            .text_color(Theme::text_muted())
                            .child(tr("orientation.noChannels"))
                            .into_any_element()
                    }),
            )
            .child(summary)
            .into_any_element()
    }

    /// "Open": lets @everyone view and write in the channel by overriding the default role on that channel only.
    fn ss_orientation_open_channel(&mut self, channel: String, role: String, cx: &mut Context<Self>) {
        let Some(s) = self.server_settings.as_mut() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        let Some(o) = s.orientation.as_mut().filter(|o| o.opening.is_none()) else { return };
        o.opening = Some(channel.clone());
        cx.notify();
        let (target, chan, role_id) = (guild.clone(), channel.clone(), role.clone());
        self.run_in_background(
            move |client| {
                use crate::rest::channels as ch;
                let find = |client: &crate::app_api::AppApi| -> Result<Option<ch::ChannelPermission>, crate::api::ApiError> {
                    Ok(ch::get_channel_permissions(client, &target, &chan)?
                        .permissions
                        .into_iter()
                        .find(|p| matches!(p.r#type, ch::ItemPermissionTargetType::Role) && p.target_id == role_id))
                };
                let mut entry = find(&client)?;
                if entry.is_none() {
                    ch::assign_bulk_permissions(&client, &target, &chan, &[role_id.clone()], &[])?;
                    entry = find(&client)?;
                }
                let entry = entry.ok_or_else(|| crate::api::ApiError::local("missing permission entry"))?;
                ch::update_channel_permission(
                    &client,
                    &target,
                    &chan,
                    &entry.id,
                    entry.allow_permissions | CHATTABLE,
                    entry.deny_permissions & !CHATTABLE,
                )?;
                api::get_onboarding_draft(&client, &target).map(|draft| draft.channel_blocks)
            },
            move |this, result, cx| {
                let failed = result.is_err();
                if let Some(o) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.orientation.as_mut())
                {
                    o.opening = None;
                    if let Ok(blocks) = result {
                        o.blocks = blocks;
                    }
                }
                if failed {
                    this.toast(crate::auth::ToastKind::Error, tr("orientation.openChannelFailed"), "", cx);
                }
                cx.notify();
            },
            cx,
        );
    }
}
