use super::*;
use crate::i18n::tr;
use crate::profile_store::Section;

const COMMAND_ROW_HEIGHT: f32 = 36.;
const COMMAND_ICON_SIZE: u32 = 20;

impl HomeView {
    pub(crate) fn bot_profile_panel(
        &self,
        person: &DMParticipant,
        guild: Option<String>,
        surface: &'static str,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let user = person.user_id;
        if person.is_bot != Some(true)
            || self.profile_blocked(user)
            || self.stores.profiles.deleted_bots.contains(&user)
        {
            return None;
        }
        let section = Section::Bot(guild.clone());
        let store = &self.stores.profiles;
        let loading = store.loading(user, &section);
        let data = store.users.get(&user).and_then(|p| p.bots.get(&guild));
        let label = |key| div().text_size(px(12.0)).text_color(palette.secondary()).child(tr(key));
        let mut panel = div()
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .px(px(if surface == "modal" { 20.0 } else { 16.0 }))
            .pb(px(12.0))
            .text_color(palette.ink)
            .text_size(px(12.0))
            .line_height(px(16.0));
        let Some(data) = data else {
            if loading {
                return Some(panel.child(label("botProfile.loading")).into_any_element());
            }
            let retry = div()
                .id(SharedString::from(format!("bot-retry-{surface}")))
                .cursor_pointer()
                .text_color(palette.ink)
                .child(tr("botProfile.retry"))
                .on_click(
                    cx.listener(move |this, _, _, cx| this.ensure_profile_sections(user, vec![section.clone()], cx)),
                );
            return Some(panel.child(label("botProfile.error")).child(retry).into_any_element());
        };

        if let Some(client) = data
            .client_id
            .as_ref()
            .filter(|s| !s.is_empty() && !loading && !data.install_guild_ids.is_empty())
        {
            let client = client.clone();
            let guilds = data.install_guild_ids.clone();
            let accent = palette.accent();
            let hover = palette.hover_from(accent);
            panel = panel.child(
                div()
                    .id(SharedString::from(format!("bot-install-{surface}")))
                    .debug_selector(move || format!("bot-install-{surface}"))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .h(px(32.0))
                    .rounded(px(8.0))
                    .bg(accent)
                    .hover(move |d| d.bg(hover))
                    .text_color(palette.on_accent())
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .child(tr("botProfile.add"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_bot_profile_oauth(client.clone(), guilds.clone(), cx)
                    })),
            );
        }

        panel = panel.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                .child(tr("botProfile.commands"))
                .child(
                    div()
                        .rounded_full()
                        .bg(alpha(palette.ink, 0.06))
                        .px(px(6.))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_size(px(10.))
                        .line_height(px(14.))
                        .text_color(palette.tertiary())
                        .child(data.commands.len().to_string()),
                ),
        );
        if data.commands.is_empty() {
            return Some(panel.child(label("botProfile.empty")).into_any_element());
        }
        let has_icons = data
            .commands
            .iter()
            .any(|cmd| cmd.icon_url.as_deref().is_some_and(|url| !url.trim().is_empty()));
        let mut images = crate::media::Images;
        let rows = data.commands.iter().enumerate().map(|(index, cmd)| {
            let enabled = !loading
                && data.guild_id == guild
                && (guild.is_some() || cmd.dm_permission)
                && !cmd.id.is_empty()
                && !cmd.application_id.is_empty();
            let hover = alpha(palette.ink, 0.085);
            let command = cmd.clone();
            let scope = guild.clone();
            div()
                .id(SharedString::from(format!("bot-command-{surface}-{user}-{index}")))
                .debug_selector(move || format!("bot-command-{surface}-{index}"))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(8.))
                .w_full()
                .h(px(COMMAND_ROW_HEIGHT))
                .px(px(6.))
                .rounded(px(6.))
                .when(has_icons, |row| {
                    let picture = cmd
                        .icon_url
                        .as_deref()
                        .map(str::trim)
                        .filter(|url| !url.is_empty())
                        .and_then(|url| images.get_fit(url, COMMAND_ICON_SIZE, cx));
                    let side = px(COMMAND_ICON_SIZE as f32);
                    row.child(div().flex_none().size(side).when_some(picture, |slot, image| {
                        slot.child(
                            crate::media::picture(image, format!("bot-icon-{surface}-{user}-{index}"))
                                .size(side)
                                .rounded(px(5.))
                                .object_fit(ObjectFit::Contain),
                        )
                    }))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .line_height(px(14.))
                        .child(
                            div()
                                .truncate()
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .child(format!("/{}", cmd.name)),
                        )
                        .when(!cmd.description.is_empty(), |row| {
                            row.child(
                                div()
                                    .truncate()
                                    .text_size(px(11.))
                                    .text_color(palette.tertiary())
                                    .child(cmd.description.clone()),
                            )
                        }),
                )
                .when(enabled, |row| {
                    row.cursor_pointer()
                        .hover(move |d| d.bg(hover))
                        .child(icon("icons/solar-alt-arrow-right-linear.svg", 12., palette.muted()))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.select_profile_command(user, scope.as_deref(), command.clone(), window, cx)
                        }))
                })
                .when(!enabled && !loading, |row| {
                    row.opacity(0.7).child(
                        div()
                            .text_size(px(10.))
                            .text_color(palette.muted())
                            .child(tr("botProfile.serverOnly")),
                    )
                })
        });
        let list = div()
            .id(SharedString::from(format!("bot-commands-{surface}-{user}")))
            .debug_selector(move || format!("bot-commands-{surface}"))
            .w_full()
            .max_h(px(COMMAND_ROW_HEIGHT * 5.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(rows);
        Some(panel.child(list).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile_store::{BotProfile, ProfileStore, Update};

    #[gpui::test]
    fn bot_profile_renders_on_all_surfaces(cx: &mut gpui::TestAppContext) {
        use crate::app_api::{CurrentUser, DMChannel};
        use crate::home::{HomeData, Load};
        use gpui::{size, Bounds};
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.realtime.snapshot_ready = true;
            home.load = Load::Ready(HomeData {
                session: std::sync::Arc::new(crate::bench::OfflineSession),
                me: CurrentUser {
                    id: 1,
                    ..Default::default()
                },
                guilds: vec![],
                friends: vec![],
                dms: vec![DMChannel {
                    id: "5".into(),
                    channel_id: "100".into(),
                    participant: Some(DMParticipant {
                        user_id: 22,
                        username: "melodi".into(),
                        display_name: "Melodi".into(),
                        is_bot: Some(true),
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
            });
            let section = Section::Bot(None);
            let rev = home.stores.profiles.reserve(22, section.clone()).unwrap();
            let commands: Vec<_> = (0..6)
                .map(|i| serde_json::json!({"name":format!("help{i}"),"description":"Help"}))
                .collect();
            let data = serde_json::from_value(serde_json::json!({
                "commands": commands,
                "client_id":"example","install_guild_ids":["8"]
            }))
            .unwrap();
            home.stores
                .profiles
                .finish(22, section, rev, Some(Update::Bot(None, data)));
            home.dm_profile_open = true;
            home.open_dm(0, cx);
            home
        });
        cx.simulate_resize(size(px(1380.), px(900.)));
        cx.update(|window, cx| window.draw(cx).clear());
        let list = cx.debug_bounds("bot-commands-dm").unwrap();
        let first = cx.debug_bounds("bot-command-dm-0").unwrap();
        assert_eq!(first.size.height, px(36.));
        assert_eq!(list.size.height, first.size.height * 5.);
        assert!(cx.debug_bounds("bot-install-dm").is_some());
        view.update(cx, |home, cx| {
            home.open_user_popover(
                22,
                false,
                Bounds::new(point(px(40.), px(70.)), size(px(36.), px(36.))),
                cx,
            )
        });
        cx.update(|window, cx| window.draw(cx).clear());
        assert!(cx.debug_bounds("bot-commands-popover").is_some());
        assert!(cx.debug_bounds("bot-install-popover").is_some());
        assert!(cx.debug_bounds("pm-fa-add").is_none());
        let more = cx.debug_bounds("pm-fa-more").expect("bot menu");
        assert_eq!(more.size.width, px(28.));
        cx.simulate_click(more.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert!(view.read_with(cx, |home, _| matches!(
            home.open_menu.as_ref().map(|menu| &menu.owner),
            Some(Owner::ProfileModal(22))
        )));
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        view.read_with(cx, |home, _| {
            assert!(home.user_popover.is_none() && home.open_menu.is_none());
            assert_eq!(home.open_scope().unwrap().1, "100");
        });
        view.update(cx, |home, cx| {
            home.open_profile_modal_for(22, true, false, cx);
        });
        cx.update(|window, cx| window.draw(cx).clear());
        assert!(cx.debug_bounds("bot-commands-modal").is_some());
        assert!(cx.debug_bounds("bot-install-modal").is_some());
        assert!(cx.debug_bounds("pm-fa-more").is_some());
        assert!(cx.debug_bounds("pm-fa-add").is_none());
        view.update(cx, |home, cx| {
            home.stores.profiles.invalidate_bot_installs();
            let section = Section::Bot(None);
            let rev = home.stores.profiles.reserve(22, section.clone()).unwrap();
            let data = serde_json::from_value(serde_json::json!({
                "commands":[{"id":"42","application_id":"700","name":"audio play","description":"Play","dm_permission":true,
                             "options":[{"name":"song","type":3,"description":"Song","required":true}]}]
            }))
            .unwrap();
            home.stores
                .profiles
                .finish(22, section, rev, Some(Update::Bot(None, data)));
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear());
        assert!(cx.debug_bounds("bot-commands-modal").is_some());
        assert!(cx.debug_bounds("bot-install-modal").is_none());
        let row = cx.debug_bounds("bot-command-modal-0").unwrap();
        cx.simulate_click(row.center(), gpui::Modifiers::none());
        cx.update(|window, cx| window.draw(cx).clear());
        view.read_with(cx, |home, cx| {
            assert!(home.profile_modal.is_none() && !home.dm_profile_open);
            assert_eq!(home.composer.read(cx).text(), "/audio play");
        });
        assert!(cx.debug_bounds("slash-command-inline").is_some());
    }

    #[test]
    fn bot_profile_scopes_and_install_rights_are_session_local() {
        let mut store = ProfileStore::default();
        let guild = Some("7".to_owned());
        let section = Section::Bot(guild.clone());
        let rev = store.reserve(22, section.clone()).unwrap();
        assert!(store.reserve(22, section.clone()).is_none());
        let data: BotProfile = serde_json::from_value(serde_json::json!({
            "commands":[{"name":"music play","description":"Play"}],
            "client_id":"example","install_guild_ids":["8"]
        }))
        .unwrap();
        store.finish(22, section, rev, Some(Update::Bot(guild.clone(), data)));
        let profile = &store.users[&22];
        assert_eq!(profile.bots[&guild].commands[0].name, "music play");
        assert!(!profile.bots.contains_key(&None));
        assert!(serde_json::to_value(profile).unwrap().get("bots").is_none());
        assert!(store.reserve(22, Section::Bot(None)).is_some());
    }
}
