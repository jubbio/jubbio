//! The Connections page (React `ConnectionsSettings.tsx`): the connected accounts with their manage panel (profile
//! visibility, disconnect) and the providers that can still be added. Texts are the web's `connections` namespace.
use super::*;
use crate::rest::connections::{ConnectionProvider, UserConnection};
use crate::theme::tw;
use crate::ui::{ConfirmDialog, Separator, VisibilitySwitch};
use gpui::FontWeight;

/// The page's own state: the providers, which row is open, the dialog and the running requests.
#[derive(Default)]
pub struct ConnectionsUi {
    pub providers: Vec<ConnectionProvider>,
    pub editing: Option<String>,
    pub confirm: Option<ConnectionProvider>,
    pub disconnecting: Option<String>,
    pub connecting: Option<String>,
    pub poll: Option<gpui::Task<()>>,
}

fn t(key: &'static str) -> SharedString {
    SharedString::from(crate::i18n::tr(key).to_owned())
}

/// `#rrggbb` of the provider as a colour (`None` for anything else).
fn hex(color: &str, alpha_byte: Option<u8>) -> Option<gpui::Rgba> {
    let digits = color.strip_prefix('#')?;
    let value = u32::from_str_radix(digits, 16).ok()?;
    let rgb = gpui::rgb(value);
    Some(alpha_byte.map_or(rgb, |byte| gpui::Rgba { a: byte as f32 / 255.0, ..rgb }))
}

/// `getIconWrapperBg`
fn wrapper_background(provider: &ConnectionProvider) -> gpui::Rgba {
    let own = hex(&provider.color, None).unwrap_or(Theme::surface_overlay());
    match provider.icon.as_str() {
        "github" => gpui::rgb(0xffffff),
        "steam" | "xbox" | "battlenet" | "roblox" => own,
        "epicgames" => gpui::rgb(0x2a2a2a),
        "kick" => gpui::rgb(0x000000),
        _ => hex(&provider.color, Some(0x20)).unwrap_or(alpha(Theme::surface_overlay(), 0.5)),
    }
}

/// `getIconColor`
fn icon_ink(provider: &ConnectionProvider) -> gpui::Rgba {
    match provider.icon.as_str() {
        "steam" | "xbox" | "epicgames" | "battlenet" | "roblox" => gpui::rgb(0xffffff),
        "kick" => gpui::rgb(0x53fc18),
        _ => hex(&provider.color, None).unwrap_or(Theme::text_secondary()),
    }
}

fn provider_icon(provider: &ConnectionProvider, size: f32, color: gpui::Rgba) -> AnyElement {
    let path = match provider.icon.as_str() {
        "github" => "icons/provider-github.svg",
        "twitch" => "icons/provider-twitch.svg",
        "steam" => "icons/provider-steam.svg",
        "xbox" => "icons/provider-xbox.svg",
        "epicgames" => "icons/provider-epicgames.svg",
        "kick" => "icons/provider-kick.svg",
        "battlenet" => "icons/provider-battlenet.svg",
        "roblox" => "icons/provider-roblox.svg",
        _ => "icons/solar-link-bold-duotone.svg",
    };
    icon(path, size, color).into_any_element()
}


fn surface() -> gpui::Div {
    div()
        .w_full()
        .rounded(px(12.0))
        .border_1()
        .border_color(Theme::border_default())
        .bg(alpha(Theme::surface_overlay(), 0.4))
        .overflow_hidden()
}

impl HomeView {
    /// Providers and the account's connections (React fetches both, minus the disabled Spotify).
    pub(super) fn settings_fetch_connections(&mut self, session: crate::C, epoch: u64, cx: &mut Context<Self>) {
        if let Some(state) = self.settings.as_mut() {
            state.connections = Some(crate::home::Fetch::Loading);
        }
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            let providers = crate::rest::connections::get_providers(&api)?;
            let connections = crate::rest::connections::get_user_connections(&api).unwrap_or_default();
            Ok::<_, crate::app_api::ApiError>((providers, connections))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.settings.as_mut() {
                    if state.fetch_epoch != epoch {
                        return;
                    }
                    state.connections = Some(match result {
                        Ok((providers, connections)) => {
                            state.connections_ui.providers = providers.into_iter().filter(|provider| provider.id != "spotify").collect();
                            crate::home::Fetch::Ready(connections)
                        }
                        Err(error) => crate::home::Fetch::Failed(error.message),
                    });
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn connections_ui_mut(&mut self) -> Option<&mut ConnectionsUi> {
        self.settings.as_mut().map(|state| &mut state.connections_ui)
    }

    /// `handleConnect`: the browser takes over the sign-in; the list is polled until the connection shows up.
    fn connection_connect(&mut self, provider: ConnectionProvider, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        if self.settings.as_ref().is_some_and(|state| state.connections_ui.connecting.is_some()) {
            return;
        }
        let id = provider.id.clone();
        if let Some(ui) = self.connections_ui_mut() {
            ui.connecting = Some(id.clone());
        }
        cx.notify();
        let authorize = {
            let (session, id) = (session.clone(), id.clone());
            cx.background_spawn(async move {
                let api = crate::app_api::AppApi::for_session(session, 0)?;
                crate::rest::connections::authorize(&api, &id)
            })
        };
        let task = cx.spawn(async move |this, cx| {
            let url = match authorize.await {
                Ok(response) => response.url,
                Err(_) => {
                    let _ = this.update(cx, |this, cx| {
                        if let Some(ui) = this.connections_ui_mut() {
                            ui.connecting = None;
                        }
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = cx.update(|cx| cx.open_url(&url));
            // two seconds apart, for at most three minutes
            for _ in 0..90 {
                cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
                let (session, wanted) = (session.clone(), id.clone());
                let list = cx
                    .background_spawn(async move {
                        let api = crate::app_api::AppApi::for_session(session, 0).ok()?;
                        crate::rest::connections::get_user_connections(&api).ok()
                    })
                    .await;
                let Some(list) = list else { continue };
                let done = list.iter().any(|connection| connection.r#type == wanted);
                let alive = this
                    .update(cx, |this, cx| {
                        if let Some(state) = this.settings.as_mut() {
                            if done {
                                state.connections = Some(crate::home::Fetch::Ready(list));
                                state.connections_ui.connecting = None;
                            }
                        }
                        cx.notify();
                        !done
                    })
                    .unwrap_or(false);
                if !alive {
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                if let Some(ui) = this.connections_ui_mut() {
                    ui.connecting = None;
                }
                cx.notify();
            });
        });
        if let Some(ui) = self.connections_ui_mut() {
            ui.poll = Some(task);
        }
    }

    fn connection_disconnect(&mut self, cx: &mut Context<Self>) {
        let Some(provider) = self.settings.as_ref().and_then(|state| state.connections_ui.confirm.clone()) else { return };
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        if let Some(ui) = self.connections_ui_mut() {
            ui.disconnecting = Some(provider.id.clone());
        }
        cx.notify();
        let id = provider.id.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::connections::disconnect(&api, &id)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(state) = this.settings.as_mut() {
                    if result.is_ok() {
                        if let Some(crate::home::Fetch::Ready(list)) = state.connections.as_mut() {
                            list.retain(|connection| connection.r#type != provider.id);
                        }
                    }
                    state.connections_ui.disconnecting = None;
                    state.connections_ui.confirm = None;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn connection_visibility(&mut self, provider: &str, visible: bool, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let id = provider.to_owned();
        let request = id.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::connections::update_visibility(&api, &request, visible)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if result.is_ok() {
                    if let Some(crate::home::Fetch::Ready(list)) = this.settings.as_mut().and_then(|state| state.connections.as_mut()) {
                        if let Some(connection) = list.iter_mut().find(|connection| connection.r#type == id) {
                            connection.is_visible = visible;
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn settings_connections_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(state) = self.settings.as_ref() else { return div().into_any_element() };
        let connections = match state.connections.as_ref() {
            Some(crate::home::Fetch::Ready(list)) => list.clone(),
            Some(crate::home::Fetch::Failed(_)) => {
                return error_row(SharedString::from(crate::i18n::tr("connections.fetchError"))).into_any_element()
            }
            _ => {
                return div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .py(px(80.0))
                    .child(crate::ui::spinner("connections-spinner", 32.0, Theme::accent_primary()))
                    .into_any_element()
            }
        };
        let (providers, editing, confirm, disconnecting, connecting) = (
            state.connections_ui.providers.clone(),
            state.connections_ui.editing.clone(),
            state.connections_ui.confirm.clone(),
            state.connections_ui.disconnecting.clone(),
            state.connections_ui.connecting.clone(),
        );
        let connection_of = |provider: &ConnectionProvider| connections.iter().find(|connection| connection.r#type == provider.id).cloned();
        let (connected, available): (Vec<_>, Vec<_>) = providers.iter().cloned().partition(|provider| connection_of(provider).is_some());

        let list = if connected.is_empty() {
            surface()
                .p(px(24.0))
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .size(px(40.0))
                        .mb(px(12.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(alpha(Theme::surface_overlay(), 0.7))
                        .child(icon("icons/solar-link-bold-duotone.svg", 20.0, Theme::text_muted())),
                )
                .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(t("connections.noConnections")))
                .child(div().mt(px(4.0)).text_size(px(11.0)).text_color(Theme::text_tertiary()).child(t("connections.noConnectionsDesc")))
                .into_any_element()
        } else {
            let mut card = surface();
            for (index, provider) in connected.iter().enumerate() {
                if index > 0 {
                    card = card.child(div().h(px(1.0)).bg(Theme::border_default()));
                }
                let connection = connection_of(provider);
                card = card.child(self.connection_row(
                    provider,
                    connection,
                    editing.as_deref() == Some(provider.id.as_str()),
                    disconnecting.as_deref() == Some(provider.id.as_str()),
                    cx,
                ));
            }
            card.into_any_element()
        };

        let mut page = super::page::page().child(
            div()
                .child(crate::ui::SectionHeader::new(t("connections.connectedAccounts")).icon("icons/solar-link-bold-duotone.svg").description(t("connections.connectedAccountsDesc")).mb(20.0).element())
                .child(list),
        );
        if !available.is_empty() {
            let mut card = surface();
            for (index, provider) in available.iter().enumerate() {
                if index > 0 {
                    card = card.child(div().h(px(1.0)).bg(Theme::border_default()));
                }
                let busy = connecting.as_deref() == Some(provider.id.as_str());
                let target = provider.clone();
                card = card.child(
                    div()
                        .id(SharedString::from(format!("connect-{}", provider.id)))
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .px(px(16.0))
                        .py(px(12.0))
                        .when(busy, |row| row.opacity(0.5))
                        .when(!busy, |row| {
                            row.cursor_pointer()
                                .hover(|style| style.bg(Theme::interactive_hover()))
                                .on_click(cx.listener(move |this, _, _, cx| this.connection_connect(target.clone(), cx)))
                        })
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .bg(wrapper_background(provider))
                                .child(provider_icon(provider, if provider.icon == "battlenet" { 24.0 } else { 20.0 }, icon_ink(provider))),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .line_height(px(20.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_secondary())
                                        .child(SharedString::from(provider.name.clone())),
                                )
                                .child(
                                    div().mt(px(2.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(SharedString::from(
                                        crate::i18n::format("connections.connectWith", &[("provider", &provider.name)]),
                                    )),
                                ),
                        )
                        .child(if busy {
                            crate::ui::spinner(SharedString::from(format!("connecting-{}", provider.id)), 16.0, Theme::text_muted()).into_any_element()
                        } else {
                            icon("icons/solar-square-arrow-right-up-bold-duotone.svg", 16.0, Theme::text_tertiary()).into_any_element()
                        }),
                );
            }
            page = page
                .child(Separator::horizontal().color(alpha(Theme::surface_overlay(), 0.7)))
                .child(div().child(crate::ui::SectionHeader::new(t("connections.addConnection")).icon("icons/lucide-plus.svg").description(t("connections.addConnectionDesc")).mb(20.0).element()).child(card));
        }
        if let Some(provider) = confirm {
            let name = provider.name.clone();
            page = page.child(
                ConfirmDialog::new("connections-disconnect", SharedString::from(crate::i18n::format("connections.disconnectConfirmTitle", &[("provider", &name)])))
                    .icon("icons/solar-link-broken-bold-duotone.svg")
                    .subtitle(t("connections.disconnectConfirmSubtitle"))
                    .description(SharedString::from(crate::i18n::format("connections.disconnectConfirmDesc", &[("provider", &name)])))
                    .confirm_label(t("connections.disconnect"))
                    .cancel_label(t("connections.cancel"))
                    .danger()
                    .loading(disconnecting.is_some())
                    .on_confirm(cx.listener(|this, _, _, cx| this.connection_disconnect(cx)))
                    .on_cancel(cx.listener(|this, _, _, cx| {
                        if let Some(ui) = this.connections_ui_mut() {
                            ui.confirm = None;
                        }
                        cx.notify();
                    }))
                    .on_dismiss({
                        let view = cx.entity();
                        move |_, cx| {
                            view.update(cx, |this, cx| {
                                if let Some(ui) = this.connections_ui_mut() {
                                    ui.confirm = None;
                                }
                                cx.notify();
                            })
                        }
                    }),
            );
        }
        page.into_any_element()
    }

    fn connection_row(
        &mut self,
        provider: &ConnectionProvider,
        connection: Option<UserConnection>,
        open: bool,
        disconnecting: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let visible = connection.as_ref().map_or(true, |connection| connection.is_visible);
        let username = connection
            .as_ref()
            .map(|connection| connection.provider_username.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| provider.name.clone());
        let face: AnyElement = div()
            .size(px(36.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(wrapper_background(provider))
            .child(provider_icon(provider, 20.0, icon_ink(provider)))
            .into_any_element();
        let own = hex(&provider.color, None).unwrap_or(Theme::surface_overlay());
        let badge = |label: SharedString, ink: gpui::Rgba, background: gpui::Rgba| {
            div()
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(4.0))
                .text_size(px(10.0))
                .line_height(px(15.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(ink)
                .bg(background)
                .child(label)
        };
        let id = provider.id.clone();
        let toggle_id = id.clone();
        let manage = {
            let id = id.clone();
            let ink = if open { Theme::accent_primary_text() } else { Theme::text_secondary() };
            div()
                .id(SharedString::from(format!("manage-{id}")))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(8.0))
                .text_size(px(12.0))
                .line_height(px(16.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .cursor_pointer()
                .text_color(ink)
                .when(open, |button| button.bg(Theme::accent_subtle()))
                .when(!open, |button| button.bg(alpha(Theme::surface_overlay(), 0.5)).hover(|style| style.bg(Theme::surface_overlay())))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(ui) = this.connections_ui_mut() {
                        ui.editing = if ui.editing.as_deref() == Some(id.as_str()) { None } else { Some(id.clone()) };
                    }
                    cx.notify();
                }))
                .child(icon(if open { "icons/lucide-chevron-up.svg" } else { "icons/lucide-chevron-down.svg" }, 12.0, ink))
                .child(t("connections.manage"))
        };
        let main = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .child(
                div().relative().flex_none().child(face).child(
                    div()
                        .absolute()
                        .bottom(px(-2.0))
                        .right(px(-2.0))
                        .size(px(16.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .border_2()
                        .border_color(Theme::surface_raised())
                        .bg(own)
                        .child(provider_icon(provider, 8.0, gpui::rgb(0xffffff))),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(username)),
                            )
                            .child(badge(
                                t("connections.connected_status"),
                                if Theme::is_dark() { tw::green_400() } else { tw::green_600() },
                                alpha(tw::green_500(), 0.1),
                            ))
                            .when(!visible, |row| row.child(badge(t("connections.hidden"), Theme::text_muted(), alpha(Theme::surface_overlay(), 0.8)))),
                    )
                    .child(div().mt(px(2.0)).text_size(px(11.0)).text_color(Theme::text_muted()).child(SharedString::from(provider.name.clone()))),
            )
            .child(manage);
        let mut row = div().child(main);
        if open {
            let ink = if Theme::is_dark() { tw::red_300() } else { tw::red_600() };
            let target = provider.clone();
            row = row.child(
                div()
                    .px(px(16.0))
                    .pb(px(16.0))
                    .pt(px(12.0))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .border_t_1()
                    .border_color(Theme::border_default())
                    .child(
                        VisibilitySwitch::new(
                            SharedString::from(format!("connection-visibility-{id}")),
                            visible,
                            t("connections.profileVisibility"),
                            t("connections.visibleOnProfile"),
                            t("connections.hiddenFromProfile"),
                        )
                        .on_change({
                            let view = cx.entity();
                            move |value, _, cx| {
                                let value = *value;
                                let id = toggle_id.clone();
                                view.update(cx, |this, cx| this.connection_visibility(&id, value, cx));
                            }
                        }),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("disconnect-{id}")))
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(alpha(tw::red_500(), 0.2))
                            .bg(alpha(tw::red_500(), 0.1))
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(ink)
                            .when(disconnecting, |button| button.opacity(0.5))
                            .when(!disconnecting, |button| {
                                button.cursor_pointer().hover(|style| style.bg(alpha(tw::red_500(), 0.2))).on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Some(ui) = this.connections_ui_mut() {
                                            ui.confirm = Some(target.clone());
                                        }
                                        cx.notify();
                                    },
                                ))
                            })
                            .child(if disconnecting {
                                crate::ui::spinner(SharedString::from(format!("disconnecting-{id}")), 12.0, ink).into_any_element()
                            } else {
                                icon("icons/solar-link-broken-bold-duotone.svg", 12.0, ink).into_any_element()
                            })
                            .child(t("connections.disconnect")),
                    ),
            );
        }
        row.into_any_element()
    }
}
