use super::*;
use crate::{
    api::ApiError,
    app_api::{AppApi, MessageQuery},
    auth::ToastKind,
    chat::message_policy::{MANAGE_MESSAGES, READ_MESSAGE_HISTORY, SEND_MESSAGES},
    i18n::{format, tr_dynamic},
    permissions::{MANAGE_CHANNELS, MUTE_MEMBERS},
    rest::{channels, guilds},
};

const KICK_MEMBERS: u64 = 1 << 1;
const BAN_MEMBERS: u64 = 1 << 2;
const MODERATE_MEMBERS: u64 = 1 << 40;
const CHANGE_SERVER_PROFILE: u64 = 1 << 44;

const COMMANDS: &[(&str, &[&str])] = &[
    ("me", &["text"]),
    ("spoiler", &["text"]),
    ("msg", &["user", "text"]),
    ("nick", &["nickname"]),
    ("poll", &[]),
    ("kick", &["user"]),
    ("ban", &["user", "reason?"]),
    ("unban", &["id", "reason?"]),
    ("timeout", &["user", "minutes", "reason?"]),
    ("untimeout", &["user", "reason?"]),
    ("slowmode", &["seconds"]),
    ("clear", &["count"]),
];

fn typed(input: &str) -> Option<(&'static str, Vec<Value>)> {
    let input = input.trim().strip_prefix('/')?;
    let (name, mut rest) = input.split_once(char::is_whitespace).unwrap_or((input, ""));
    let &(name, args) = COMMANDS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name))?;
    let mut values = Vec::new();
    for (i, arg) in args.iter().enumerate() {
        rest = rest.trim();
        let (value, next) = if i + 1 == args.len() {
            (rest, "")
        } else {
            rest.split_once(char::is_whitespace).unwrap_or((rest, ""))
        };
        values.push(json!({"name": arg.trim_end_matches('?'), "value": value}));
        rest = next;
    }
    if !rest.trim().is_empty() {
        values.push(json!({"name": "extra", "value":rest}));
    }
    Some((name, values))
}

#[derive(Debug, PartialEq)]
enum Action {
    Text(String),
    Poll,
    Msg(i64, String),
    Nick(String),
    Kick(i64),
    Ban(i64, Option<String>),
    Unban(i64, Option<String>),
    Timeout(i64, i64, Option<String>),
    Untimeout(i64, Option<String>),
    Slowmode(i64),
    Clear(u32),
}

fn action(name: &str, options: &[Value]) -> Option<Action> {
    let arg = |key: &str| {
        options
            .iter()
            .find(|o| o["name"] == key)
            .and_then(|o| o["value"].as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let target = || {
        let raw = arg("user").or_else(|| arg("id"))?;
        let id = raw
            .strip_prefix("<@")
            .and_then(|s| s.strip_suffix('>'))
            .map(|s| s.strip_prefix('!').unwrap_or(s))
            .unwrap_or(raw);
        id.bytes()
            .all(|ch| ch.is_ascii_digit())
            .then(|| id.parse::<i64>().ok())
            .flatten()
            .filter(|n| (1..=9_007_199_254_740_991).contains(n))
    };
    let number = |key: &str, low: i64, high: i64| {
        let raw = arg(key)?;
        if !raw.bytes().all(|ch| ch.is_ascii_digit()) {
            return None;
        }
        raw.parse::<i64>().ok().filter(|n| (low..=high).contains(n))
    };
    let reason = arg("reason").map(str::to_owned);
    Some(match name {
        "me" => Action::Text(format!("*{}*", arg("text")?)),
        "spoiler" => Action::Text(format!("||{}||", arg("text")?)),
        "msg" => Action::Msg(target()?, arg("text")?.into()),
        "nick" => Action::Nick(arg("nickname")?.into()),
        "poll" if arg("extra").is_none() => Action::Poll,
        "kick" => Action::Kick(target()?),
        "ban" => Action::Ban(target()?, reason),
        "unban" => Action::Unban(target()?, reason),
        "timeout" => Action::Timeout(target()?, number("minutes", 1, 40320)?, reason),
        "untimeout" => Action::Untimeout(target()?, reason),
        "slowmode" => Action::Slowmode(number("seconds", 0, 21600)?),
        "clear" => Action::Clear(number("count", 1, 100)? as u32),
        _ => return None,
    })
}

fn execute(api: &AppApi, (guild, channel): &Scope, task: Action) -> Result<Option<Vec<String>>, ApiError> {
    match task {
        Action::Clear(count) => {
            let page = api.list_messages(
                guild,
                channel,
                &MessageQuery {
                    limit: Some(count),
                    ..Default::default()
                },
            )?;
            let ids: Vec<_> = page.messages.into_iter().map(|m| m.id).collect();
            if ids.len() > count as usize || ids.iter().collect::<HashSet<_>>().len() != ids.len() {
                return Err(ApiError::local("Invalid selection"));
            }
            return Ok(Some(ids));
        }
        Action::Msg(user, text) => {
            api.send_dm(user, &text)?;
        }
        Action::Nick(nickname) => {
            guilds::update_server_profile(
                api,
                guild,
                &api.session_user()?.id.to_string(),
                &guilds::UpdateServerProfilePayload {
                    nickname: Some(nickname),
                    ..Default::default()
                },
            )?;
        }
        Action::Slowmode(seconds) => {
            channels::update_channel(
                api,
                guild,
                channel,
                &channels::UpdateChannelPayload {
                    slowmode_seconds: Some(seconds),
                    ..Default::default()
                },
            )?;
        }
        Action::Kick(user) => {
            if guilds::bulk_kick_members(api, guild, &[user.to_string()])?.successful == 0 {
                return Err(ApiError::local("Kick failed"));
            }
        }
        Action::Ban(user, reason) => {
            if !guilds::ban_member(
                api,
                guild,
                &guilds::BanPayload {
                    user_id: Some(user),
                    reason,
                    delete_message_seconds: Some(0),
                    ..Default::default()
                },
            )?
            .success
            {
                return Err(ApiError::local("Ban failed"));
            }
        }
        Action::Unban(user, reason) => {
            guilds::unban_member(api, guild, user, reason.as_deref())?;
        }
        Action::Timeout(user, minutes, reason) => {
            let until = (chrono::Utc::now() + chrono::Duration::minutes(minutes)).to_rfc3339();
            guilds::timeout_member(api, guild, &user.to_string(), &guilds::TimeoutPayload { until, reason })?;
        }
        Action::Untimeout(user, reason) => {
            guilds::clear_member_timeout(
                api,
                guild,
                &user.to_string(),
                Some(&guilds::TimeoutClearPayload { reason }),
            )?;
        }
        Action::Text(_) | Action::Poll => unreachable!(),
    }
    Ok(None)
}

impl HomeView {
    fn allows_builtin(&self, guild: &str, name: &str) -> bool {
        match name {
            "me" | "spoiler" => true,
            _ if guild.is_empty() => false,
            "msg" => true,
            "nick" => {
                self.resolved_guild_access(guild).owner
                    || (self.has_nexus() && self.guild_permission(guild, CHANGE_SERVER_PROFILE))
            }
            "poll" => self.can_create_poll(),
            "kick" => self.guild_permission(guild, MODERATE_MEMBERS | KICK_MEMBERS),
            "ban" | "unban" => self.guild_permission(guild, MODERATE_MEMBERS | BAN_MEMBERS),
            "timeout" | "untimeout" => self.guild_permission(guild, MODERATE_MEMBERS | MUTE_MEMBERS),
            "slowmode" => {
                self.guild_permission(guild, MANAGE_CHANNELS) && self.message_channel_permission(MANAGE_CHANNELS)
            }
            "clear" => {
                self.message_channel_permission(MANAGE_MESSAGES)
                    && self.message_channel_permission(READ_MESSAGE_HISTORY)
            }
            _ => false,
        }
    }

    pub(super) fn builtin_commands(&self, guild: &str, query: &str) -> Vec<SlashCommand> {
        let label = |name: &str| tr_dynamic(&format!("builtinSlash.{name}")).to_owned();
        COMMANDS
            .iter()
            .filter(|(name, _)| name.contains(query) && self.allows_builtin(guild, name))
            .map(|&(name, args)| SlashCommand {
                id: format!("{BUILTIN}:{name}"),
                application_id: BUILTIN.into(),
                name: name.into(),
                description: label(name),
                options: Some(
                    args.iter()
                        .map(|arg| {
                            let key = arg.trim_end_matches('?');
                            SlashCommandOption {
                                name: key.into(),
                                r#type: 3,
                                required: Some(!arg.ends_with('?')),
                                description: label(key),
                                autocomplete: Some(key == "user"),
                                ..Default::default()
                            }
                        })
                        .collect(),
                ),
                ..Default::default()
            })
            .collect()
    }

    pub(super) fn search_builtin_members(
        &mut self,
        guild: String,
        value: String,
        request: u64,
        cx: &mut Context<Self>,
    ) {
        let excluded = self.message_ui.slash.draft.as_ref()
            .filter(|draft| draft.command.name == "msg")
            .and_then(|_| self.data().map(|data| data.me.id));
        self.run_in_background(
            move |api| guilds::search_guild_members(&api, &guild, value.trim_start_matches('@'), None),
            move |this, result, cx| {
                let Some(active) = this
                    .message_ui
                    .slash
                    .draft
                    .as_mut()
                    .and_then(|d| d.autocomplete.as_mut())
                    .filter(|active| active.request == request)
                else {
                    return;
                };
                active.choices = Some(
                    result
                        .unwrap_or_default()
                        .into_iter()
                        .filter(|m| m.user_id > 0 && Some(m.user_id) != excluded && !m.username.trim().is_empty())
                        .take(10)
                        .map(|m| Choice {
                            name: m
                                .nickname
                                .filter(|s| !s.trim().is_empty())
                                .or_else(|| m.display_name.filter(|s| !s.trim().is_empty()))
                                .unwrap_or_else(|| m.username.clone()),
                            value: json!(m.user_id.to_string()),
                            member: Some(MemberProfile {
                                username: m.username,
                                avatar: m.avatar_url,
                            }),
                        })
                        .collect(),
                );
                cx.notify();
            },
            cx,
        );
    }

    pub(super) fn try_typed_builtin(&mut self, cx: &mut Context<Self>) -> bool {
        if self.editing.is_some() {
            return false;
        }
        let Some((name, args)) = typed(self.composer.read(cx).text()) else {
            return false;
        };
        self.run_builtin(name, args, cx);
        true
    }

    // Alternative sends must not turn private arguments into channel text.
    pub(crate) fn has_composer_command(&self, cx: &Context<Self>) -> bool {
        self.message_ui.slash.draft.is_some() || typed(self.composer.read(cx).text()).is_some()
    }

    pub(super) fn run_builtin(&mut self, name: &str, options: Vec<Value>, cx: &mut Context<Self>) {
        let Some(scope) = self
            .command_scope()
            .filter(|(guild, _)| self.allows_builtin(guild, name) && self.message_channel_permission(SEND_MESSAGES))
        else {
            self.toast(ToastKind::Error, tr("builtinSlash.forbidden"), "", cx);
            return;
        };
        let Some(task) = action(name, &options) else {
            self.toast(ToastKind::Error, tr("builtinSlash.invalid"), "", cx);
            return;
        };
        match task {
            Action::Msg(user, _) if self.data().is_some_and(|data| user == data.me.id) => {
                self.toast(ToastKind::Error, tr("builtinSlash.invalid"), "", cx);
                return;
            }
            Action::Text(text) => {
                self.send_prepared_text(text, Vec::new(), cx);
                return;
            }
            Action::Poll => {
                self.clear_composer_command();
                self.clear_message_draft(&scope.1, cx);
                self.open_poll_creator(cx);
                return;
            }
            _ => {}
        }
        let request = crate::navigation::next_request_epoch();
        let generation = self.realtime.generation;
        let name = name.to_owned();
        let submitted = self.composer.read(cx).text().to_owned();
        self.message_ui.slash.builtin_request = Some(request);
        let target = scope.clone();
        self.run_in_background(
            move |api| execute(&api, &target, task),
            move |this, result, cx| {
                if this.message_ui.slash.builtin_request != Some(request) {
                    return;
                }
                this.message_ui.slash.builtin_request = None;
                if this.realtime.generation != generation
                    || this.command_scope().as_ref() != Some(&scope)
                    || this.composer.read(cx).text() != submitted
                {
                    return;
                }
                match result {
                    Ok(Some(ids)) if ids.is_empty() => this.toast(ToastKind::Error, tr("builtinSlash.empty"), "", cx),
                    Ok(preview) => {
                        this.clear_composer_command();
                        this.clear_message_draft(&scope.1, cx);
                        if let Some(ids) = preview {
                            this.preview_clear(scope, ids);
                        } else {
                            this.toast(
                                ToastKind::Success,
                                &format("builtinSlash.done", &[("command", &name)]),
                                "",
                                cx,
                            );
                        }
                    }
                    Err(_) => this.toast(ToastKind::Error, tr("builtinSlash.failed"), "", cx),
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(in crate::chat) fn can_clear_messages(&self, guild: &str, channel: &str) -> bool {
        self.command_scope().is_some_and(|(g, c)| g == guild && c == channel)
            && self.allows_builtin(guild, "clear")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(input: &str) -> Option<Action> {
        let (name, args) = typed(input)?;
        action(name, &args)
    }

    #[gpui::test]
    fn selected_member_is_an_atomic_mention_with_a_private_id(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-search".into(), cx);
            home.bench = None;
            home
        });
        cx.simulate_resize(gpui::size(px(1250.0), px(800.0)));
        cx.update(|window, cx| {
            view.update(cx, |home, cx| {
                let guild = home.command_scope().unwrap().0;
                let command = home.builtin_commands(&guild, "msg").pop().unwrap();
                home.choose_composer_command(command, window, cx);
            });
            window.draw(cx).clear();
        });
        let show_choices = |home: &mut HomeView, cx: &mut Context<HomeView>| {
            let draft = home.message_ui.slash.draft.as_mut().unwrap();
            draft.autocomplete = Some(Autocomplete {
                index: 0,
                selected: 0,
                request: 123,
                interaction: None,
                scroll: gpui::ScrollHandle::new(),
                choices: Some(
                    ["71", "72"]
                        .map(|id| Choice {
                            name: "Deniz".into(),
                            value: json!(id),
                            member: Some(MemberProfile {
                                username: format!("deniz{id}"),
                                avatar: None,
                            }),
                        })
                        .to_vec(),
                ),
            });
            cx.notify();
        };
        cx.update(|window, cx| {
            view.update(cx, show_choices);
            window.draw(cx).clear();
        });
        let row = cx.debug_bounds("slash-suggestion-0").unwrap();
        cx.simulate_click(row.center(), gpui::Modifiers::none());
        assert!(cx.debug_bounds("slash-member").is_some());
        cx.simulate_keystrokes("h i");
        view.read_with(cx, |home, cx| {
            let draft = home.message_ui.slash.draft.as_ref().unwrap();
            assert_eq!(draft.option_text("user", ""), "71");
            assert!(draft.options[0].read(cx).text().is_empty());
            assert_eq!(draft.options[1].read(cx).text(), "hi");
        });
        let chip = cx.debug_bounds("slash-member").unwrap();
        cx.simulate_click(chip.center(), gpui::Modifiers::none());
        assert!(cx.debug_bounds("slash-member").is_none());
        cx.update(|window, cx| {
            view.update(cx, show_choices);
            window.draw(cx).clear();
        });
        cx.simulate_keystrokes("down enter");
        view.read_with(cx, |home, _| {
            let draft = home.message_ui.slash.draft.as_ref().unwrap();
            assert_eq!(draft.option_text("user", ""), "72");
        });
        cx.simulate_keystrokes("shift-tab backspace");
        view.read_with(cx, |home, _| {
            let draft = home.message_ui.slash.draft.as_ref().unwrap();
            assert_eq!(draft.option_text("user", ""), "");
        });
    }

    #[gpui::test]
    fn native_menu_and_clear_preview_are_scoped(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut home = HomeView::create(cx, false);
            home.bench_start("chat-search".into(), cx);
            home.bench = None;
            home
        });
        cx.update(|window, cx| {
            view.update(cx, |home, cx| {
                let scope = home.command_scope().unwrap();
                let guild = scope.0.clone();
                assert!(!guild.is_empty());
                home.message_ui.permission_cache = Some((guild.clone(), BAN_MEMBERS, false));
                assert!(home.allows_builtin(&guild, "ban"));
                assert!(home.allows_builtin(&guild, "unban"));
                assert!(!home.allows_builtin(&guild, "kick"));
                assert!(!home.allows_builtin(&guild, "timeout"));
                home.message_ui.permission_cache = Some((guild.clone(), MODERATE_MEMBERS, false));
                assert!(home.allows_builtin(&guild, "kick"));
                assert!(home.allows_builtin(&guild, "untimeout"));
                assert_eq!(home.builtin_commands("", "").len(), 2);
                home.message_ui.permission_cache = Some((guild.clone(), 0, true));
                let profile = home.resolved_guild_access(&guild).owner || home.has_nexus();
                assert_eq!(home.builtin_commands(&guild, "").len(), 11 + usize::from(profile));
                home.preview_clear(scope, vec!["19".into(), "21".into()]);
                home.sync_message_selection();
                assert!(home.bulk_delete_layer(cx).is_some());
                assert!(!home.selecting_messages());
                assert!(home.dismiss_message_selection(cx));
                assert!(home.bulk_delete_layer(cx).is_none());
                home.preview_clear((guild.clone(), "other".into()), vec!["22".into()]);
                assert!(home.bulk_delete_layer(cx).is_none());
                let bot = SlashCommand {
                    application_id: "710".into(),
                    name: "spoiler".into(),
                    bot_name: Some("Example".into()),
                    ..Default::default()
                };
                home.message_ui.slash.commands.insert(guild, (Instant::now(), vec![bot]));
                home.composer.read(cx).focus(window);
            });
            window.draw(cx).clear();
        });
        cx.simulate_keystrokes("/ s p o");
        assert!(cx.debug_bounds("composer-bot-jubbio:builtin").is_none());
        let local = cx.debug_bounds("composer-command-0").unwrap();
        let header = cx.debug_bounds("composer-bot-710").unwrap();
        let bot = cx.debug_bounds("composer-command-1").unwrap();
        assert!(local.bottom() <= header.top() && header.bottom() <= bot.top());
        cx.simulate_keystrokes("tab");
        view.read_with(cx, |home, _| {
            let draft = home.message_ui.slash.draft.as_ref().unwrap();
            assert_eq!(draft.command.application_id, BUILTIN);
            assert_eq!(draft.command.name, "spoiler");
            assert_eq!(draft.options.len(), 1);
        });
    }

    #[test]
    fn builtin_limits_and_private_text() {
        assert_eq!(parse("/clear 1"), Some(Action::Clear(1)));
        assert_eq!(parse("/clear 100"), Some(Action::Clear(100)));
        for invalid in [
            "/clear",
            "/clear -1",
            "/clear 101",
            "/clear 3.5",
            "/clear 5 2",
            "/timeout 1 0",
            "/slowmode 21601",
            "/msg 0 hello",
            "/kick <@23",
            "/shrug",
            "/tableflip",
            "/unflip",
            "/thread",
            "/gif",
            "/tenor",
        ] {
            assert_eq!(parse(invalid), None, "{invalid}");
        }
        assert_eq!(
            parse("/msg <@12> merhaba dünya"),
            Some(Action::Msg(12, "merhaba dünya".into()))
        );
        assert_eq!(
            parse("/timeout 7 20 çok fazla spam"),
            Some(Action::Timeout(7, 20, Some("çok fazla spam".into())))
        );
        assert_eq!(parse("/slowmode 0"), Some(Action::Slowmode(0)));
        assert_eq!(parse("/spoiler sürpriz"), Some(Action::Text("||sürpriz||".into())));
    }
}
