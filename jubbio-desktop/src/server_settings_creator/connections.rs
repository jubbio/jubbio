use super::*;

impl HomeView {
    fn ss_creator_connect(&mut self, cx: &mut Context<Self>) {
        if !self.ss_creator_allowed() {
            return;
        }
        let Some(s) = self.server_settings.as_mut() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        let Some(c) = s
            .creator
            .as_mut()
            .filter(|c| !c.busy && c.connecting.is_none() && matches!(c.platform.as_str(), "twitch" | "kick"))
        else {
            return;
        };
        let platform = c.platform.clone();
        c.connecting = Some(platform.clone());
        c.poll_request = crate::navigation::next_request_epoch();
        let request = c.poll_request;
        let provider = platform.clone();
        self.run_in_background(
            move |api| crate::rest::connections::authorize(&api, &provider),
            move |this, result, cx| {
                let Some(c) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.creator.as_mut())
                    .filter(|c| c.poll_request == request && c.connecting.as_ref() == Some(&platform))
                else {
                    return;
                };
                match result {
                    Ok(response) => {
                        if !(response.url.starts_with("https://") || (cfg!(debug_assertions) && response.url.starts_with("http://localhost"))) {
                            c.connecting = None;
                            c.error = Some(crate::i18n::tr("connections.connectError").to_owned());
                            cx.notify();
                            return;
                        }
                        cx.open_url(&response.url);
                        this.ss_creator_poll(guild.clone(), instance, request, platform.clone(), 0, cx);
                    }
                    Err(error) => {
                        c.connecting = None;
                        c.error = Some(error.message);
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    /// No browser credentials are handled by GPUI. Polls stop on cancellation, panel replacement,
    /// tab exit or after three minutes, including failures to fetch the account list.
    fn ss_creator_poll(
        &mut self,
        guild: String,
        instance: u64,
        request: u64,
        platform: String,
        attempt: usize,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
            let _ = this.update(cx, |this, cx| {
                let Some(s) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                else {
                    return;
                };
                let Some(c) = s
                    .creator
                    .as_mut()
                    .filter(|c| c.poll_request == request && c.connecting.as_ref() == Some(&platform))
                else {
                    return;
                };
                if s.active != "creator-stream" || attempt >= 90 {
                    c.connecting = None;
                    cx.notify();
                    return;
                }
                let target = guild.clone();
                let provider = platform.clone();
                this.run_in_background(
                    move |api| crate::rest::connections::get_user_connections(&api),
                    move |this, result, cx| {
                        let Some(s) = this
                            .server_settings
                            .as_mut()
                            .filter(|s| s.guild_id == target && s.instance == instance)
                        else {
                            return;
                        };
                        let Some(c) = s
                            .creator
                            .as_mut()
                            .filter(|c| c.poll_request == request && c.connecting.as_ref() == Some(&provider))
                        else {
                            return;
                        };
                        if s.active != "creator-stream" {
                            c.connecting = None;
                            cx.notify();
                            return;
                        }
                        if let Ok(list) = result {
                            let connected = list.iter().find(|v| v.r#type == provider).cloned();
                            c.connections = list;
                            if let Some(connection) = connected {
                                c.connecting = None;
                                if !connection.provider_username.is_empty() {
                                    c.channels
                                        .insert(provider.clone(), connection.provider_username.clone());
                                    if c.platform == provider {
                                        c.channel
                                            .update(cx, |input, cx| input.set_text(&connection.provider_username, cx));
                                    }
                                }
                                cx.notify();
                                return;
                            }
                        }
                        this.ss_creator_poll(target.clone(), instance, request, provider.clone(), attempt + 1, cx);
                    },
                    cx,
                );
            });
        })
        .detach();
    }

    /// What sits under the platform tabs: the linked account, the request to link one (Twitch and Kick), or the free channel field.
    pub(super) fn ss_creator_connection(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = self.server_settings.as_ref().unwrap().creator.as_ref().unwrap();
        let tr = crate::i18n::tr;
        if !matches!(c.platform.as_str(), "twitch" | "kick") {
            // YouTube: no account to link, the channel is typed
            return div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(div().text_size(px(12.0)).font(crate::theme::inter(gpui::FontWeight::MEDIUM)).text_color(Theme::text_tertiary()).child(tr("creatorPanel.channelName")))
                .child(Field::new("ss-creator-channel", &c.channel))
                .child(div().text_size(px(11.0)).text_color(Theme::text_muted()).child(tr("creatorPanel.channelHint")))
                .into_any_element();
        }
        let (name, color) = if c.platform == "twitch" { ("Twitch", 0x9146ff) } else { ("Kick", 0x53fc18) };
        if let Some(connection) = c.connections.iter().find(|v| v.r#type == c.platform) {
            // the linked account
            return div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .p(px(12.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(alpha(gpui::rgb(0x22c55e), 0.2))
                .bg(alpha(gpui::rgb(0x22c55e), 0.05))
                .child(match connection.provider_avatar.clone().filter(|url| !url.is_empty()) {
                    Some(url) => gpui::img(SharedString::from(url)).size(px(32.0)).flex_none().rounded_full().object_fit(gpui::ObjectFit::Cover).into_any_element(),
                    None => div()
                        .size(px(32.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(Theme::surface_overlay())
                        .child(div().size(px(12.0)).rounded_full().bg(gpui::rgb(color)))
                        .into_any_element(),
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().truncate().text_size(px(14.0)).font(crate::theme::inter(gpui::FontWeight::MEDIUM)).text_color(Theme::text_primary()).child(connection.provider_username.clone()))
                                .child(
                                    div()
                                        .flex_none()
                                        .px(px(6.0))
                                        .py(px(2.0))
                                        .rounded(px(4.0))
                                        .bg(alpha(gpui::rgb(0x22c55e), 0.1))
                                        .text_size(px(10.0))
                                        .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                                        .text_color(gpui::rgb(0x4ade80))
                                        .child(tr("privacy.linked")),
                                ),
                        )
                        .child(div().mt(px(2.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(tr("creatorPanel.linkedDesc"))),
                )
                .child(icon("icons/solar-verified-check-bold.svg", 20.0, gpui::rgb(0x4ade80)))
                .into_any_element();
        }
        // not linked: the warning and the button that starts the link
        let connecting = c.connecting.is_some();
        let busy = c.busy;
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .p(px(12.0))
                    .rounded(px(8.0))
                    .border_1()
                    .border_color(alpha(gpui::rgb(0xf59e0b), 0.2))
                    .bg(alpha(gpui::rgb(0xf59e0b), 0.05))
                    .child(div().mt(px(2.0)).child(icon("icons/solar-shield-warning-bold-duotone.svg", 20.0, gpui::rgb(0xfbbf24))))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(14.0)).font(crate::theme::inter(gpui::FontWeight::MEDIUM)).text_color(Theme::text_secondary()).child(tr("creatorPanel.connectionRequired")))
                            .child(div().mt(px(2.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(tr("creatorPanel.connectionRequiredDesc"))),
                    ),
            )
            .child(
                div()
                    .id("ss-creator-connect")
                    .w_full()
                    .h(px(40.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .text_size(px(14.0))
                    .font(crate::theme::inter(gpui::FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .when(connecting || busy, |d| d.opacity(0.5))
                    .when(!connecting && !busy, |d| d.cursor_pointer().hover(|s| s.bg(Theme::interactive_hover())))
                    .child(if connecting {
                        crate::ui::spinner("ss-creator-connecting", 16.0, Theme::text_muted()).into_any_element()
                    } else {
                        div().size(px(12.0)).rounded_full().bg(gpui::rgb(color)).into_any_element()
                    })
                    .child(SharedString::from(tr("connections.connectWith").replace("{{platform}}", name)))
                    .on_click(cx.listener(|this, _, _, cx| this.ss_creator_connect(cx))),
            )
            .when(connecting, |d| {
                d.child(
                    Button::new("ss-creator-connect-cancel", crate::i18n::tr("common.cancel"))
                        .variant(ButtonVariant::Ghost)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(c) = this.server_settings.as_mut().and_then(|s| s.creator.as_mut()) {
                                c.connecting = None;
                                c.poll_request = crate::navigation::next_request_epoch();
                                cx.notify();
                            }
                        })),
                )
            })
            .into_any_element()
    }
}
