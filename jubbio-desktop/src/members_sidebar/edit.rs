use crate::{
    home::HomeView,
    input::{Edited, TextInput},
    rest::guilds::{ServerProfile, UpdateServerProfilePayload},
    theme::Theme,
    ui::{confirm::ConfirmDialog, Field},
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity};

pub(crate) struct MemberEdit {
    guild: String,
    user: i64,
    request: u64,
    nickname: Entity<TextInput>,
    profile: ServerProfile,
    remove_avatar: bool,
    remove_bio: bool,
    remove_pronouns: bool,
    loading: bool,
    busy: bool,
    reset: bool,
}

impl HomeView {
    pub(crate) fn open_member_edit(&mut self, user: i64, cx: &mut Context<Self>) {
        let Some((Some(guild), _)) = self.open_scope() else {
            return;
        };
        if !self.guild_permission(&guild, 35_184_372_088_832) {
            return;
        }
        let nickname = cx
            .new(|cx| TextInput::new(crate::i18n::tr("profile.serverNicknamePlaceholder"), false, cx).with_max_len(32));
        cx.subscribe(&nickname, |_, _, _: &Edited, cx| cx.notify()).detach();
        let request = crate::navigation::next_request_epoch();
        self.member_edit = Some(MemberEdit {
            guild: guild.clone(),
            user,
            request,
            nickname,
            profile: Default::default(),
            remove_avatar: false,
            remove_bio: false,
            remove_pronouns: false,
            loading: true,
            busy: false,
            reset: false,
        });
        self.run_in_background(
            move |api| crate::rest::guilds::get_server_profile(&api, &guild, &user.to_string()),
            move |this, result, cx| {
                let Some(state) = this.member_edit.as_mut().filter(|state| state.request == request) else {
                    return;
                };
                state.loading = false;
                if let Ok(response) = result {
                    state.profile = response.server_profile.unwrap_or_default();
                    let value = state.profile.nickname.clone().unwrap_or_default();
                    state.nickname.update(cx, |input, cx| input.set_text(&value, cx));
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn save_member_edit(&mut self, reset: bool, cx: &mut Context<Self>) {
        let Some(state) = self.member_edit.as_ref().filter(|state| !state.busy && !state.loading) else {
            return;
        };
        if !self.guild_permission(&state.guild, 35_184_372_088_832) {
            return;
        }
        let (guild, user, request) = (state.guild.clone(), state.user, state.request);
        let nickname = state.nickname.read(cx).text().to_owned();
        if nickname
            .chars()
            .any(|c| !c.is_alphanumeric() && !c.is_whitespace() && !matches!(c, '.' | '_' | '-'))
        {
            return;
        }
        let payload = UpdateServerProfilePayload {
            nickname: (nickname != state.profile.nickname.clone().unwrap_or_default()).then_some(nickname),
            avatar_url: state.remove_avatar.then(String::new),
            bio: state.remove_bio.then(String::new),
            pronouns: state.remove_pronouns.then(String::new),
            ..Default::default()
        };
        self.member_edit.as_mut().unwrap().busy = true;
        self.run_in_background(
            move |api| {
                if reset {
                    crate::rest::guilds::delete_server_profile(&api, &guild, &user.to_string()).map(|_| ())
                } else {
                    crate::rest::guilds::update_server_profile(&api, &guild, &user.to_string(), &payload).map(|_| ())
                }
            },
            move |this, result, cx| {
                if let Some(state) = this.member_edit.as_mut().filter(|state| state.request == request) {
                    state.busy = false;
                    if result.is_ok() {
                        if reset {
                            state.profile = ServerProfile::default();
                            state.reset = false;
                            state.remove_avatar = false;
                            state.remove_bio = false;
                            state.remove_pronouns = false;
                            state.nickname.update(cx, |input, cx| input.set_text("", cx));
                        } else {
                            this.member_edit = None;
                        }
                    }
                }
                if result.is_ok() {
                    this.stores.profiles.remove(user);
                    if let Some((guild, channel)) = this
                        .server
                        .as_ref()
                        .and_then(|s| s.channel.clone().map(|c| (s.guild, c)))
                    {
                        this.load_members(guild, channel, cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn dismiss_member_edit(&mut self, cx: &mut Context<Self>) {
        if self.member_edit.as_ref().is_some_and(|s| !s.busy) {
            self.member_edit = None;
            cx.notify();
        }
    }

    pub(crate) fn member_edit_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.member_edit.as_ref()?;
        if !self.guild_permission(&state.guild, 35_184_372_088_832) {
            return None;
        }
        let busy = state.busy;
        let loading = state.loading;
        let reset = state.reset;
        let nickname = state.nickname.clone();
        let text = nickname.read(cx).text();
        let dirty = text != state.profile.nickname.as_deref().unwrap_or("") || state.remove_avatar || state.remove_bio || state.remove_pronouns;
        let valid = text
            .chars()
            .all(|c| c.is_alphanumeric() || c.is_whitespace() || matches!(c, '.' | '_' | '-'));
        let name = self
            .participant_from_any(state.user)
            .map(|p| p.display_name)
            .unwrap_or_default();
        let mut body = div().w_full().flex().flex_col().gap(px(16.0));
        if loading {
            body = body.child(crate::i18n::tr("profile.loadingServerProfile"));
        } else {
            let face = state
                .profile
                .avatar_url
                .as_deref()
                .filter(|_| !state.remove_avatar)
                .map(str::to_owned);
            let bio = state.profile.bio.clone().filter(|_| !state.remove_bio);
            let pronouns = state.profile.pronouns.clone().filter(|_| !state.remove_pronouns);
            let remove_avatar =
                state.profile.avatar_url.as_ref().is_some_and(|url| !url.is_empty()) && !state.remove_avatar;
            let remove_bio = state.profile.bio.as_ref().is_some_and(|bio| !bio.is_empty()) && !state.remove_bio;
            let remove_pronouns = state.profile.pronouns.as_ref().is_some_and(|pronouns| !pronouns.is_empty()) && !state.remove_pronouns;
            let preview_name = if text.is_empty() { name.clone() } else { text.to_owned() };
            let preview = self.avatar_animated(face.as_deref(), &preview_name, 48.0, 14.0, cx);
            body = body
                .child(
                    div()
                        .p(px(16.0))
                        .rounded(px(12.0))
                        .bg(Theme::surface_inset())
                        .flex()
                        .gap(px(12.0))
                        .items_center()
                        .child(preview)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(preview_name)
                                .children(crate::profile_theme::pronouns(pronouns.as_deref(), Theme::text_primary()))
                                .children(bio.clone().map(|bio| {
                                    div()
                                        .truncate()
                                        .text_size(px(12.0))
                                        .text_color(Theme::text_muted())
                                        .child(bio)
                                })),
                        ),
                )
                .child(Field::new("member-nickname", &nickname).label(crate::i18n::tr("profile.serverNickname")));
            if remove_avatar {
                body = body.child(
                    div()
                        .id("member-avatar-remove")
                        .cursor_pointer()
                        .text_color(Theme::danger())
                        .child(format!(
                            "{} · {}",
                            crate::i18n::tr("profile.profilePicture"),
                            crate::i18n::tr("profile.remove")
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(state) = this.member_edit.as_mut().filter(|s| !s.busy) {
                                state.remove_avatar = true;
                            }
                            cx.notify();
                        })),
                );
            }
            if remove_pronouns {
                body = body.child(
                    div()
                        .id("member-pronouns-remove")
                        .cursor_pointer()
                        .text_color(Theme::danger())
                        .child(format!(
                            "{} · {}",
                            crate::i18n::tr("profile.serverPronouns"),
                            crate::i18n::tr("profile.remove")
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(state) = this.member_edit.as_mut().filter(|s| !s.busy) {
                                state.remove_pronouns = true;
                            }
                            cx.notify();
                        })),
                );
            }
            if remove_bio {
                body = body.child(
                    div()
                        .id("member-bio-remove")
                        .cursor_pointer()
                        .text_color(Theme::danger())
                        .child(format!(
                            "{} · {}",
                            crate::i18n::tr("profile.serverBio"),
                            crate::i18n::tr("profile.remove")
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(state) = this.member_edit.as_mut().filter(|s| !s.busy) {
                                state.remove_bio = true;
                            }
                            cx.notify();
                        })),
                );
            }
            body = body.child(
                div()
                    .id("member-reset")
                    .cursor_pointer()
                    .text_color(Theme::danger())
                    .child(crate::i18n::tr("profile.resetServerProfile"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(state) = this.member_edit.as_mut().filter(|s| !s.busy) {
                            state.reset = true;
                        }
                        cx.notify();
                    })),
            );
        }
        let save = cx.entity();
        let cancel = cx.entity();
        let dismiss = cx.entity();
        if reset {
            return Some(
                ConfirmDialog::new("member-reset-confirm", crate::i18n::tr("profile.resetServerProfile"))
                    .danger()
                    .loading(busy)
                    .cancel_disabled(busy)
                    .on_confirm(move |_, _, cx| save.update(cx, |this, cx| this.save_member_edit(true, cx)))
                    .on_cancel(move |_, _, cx| {
                        cancel.update(cx, |this, cx| {
                            if let Some(state) = this.member_edit.as_mut().filter(|s| !s.busy) {
                                state.reset = false;
                            }
                            cx.notify();
                        })
                    })
                    .on_dismiss(move |_, cx| {
                        dismiss.update(cx, |this, cx| {
                            if let Some(state) = this.member_edit.as_mut().filter(|s| !s.busy) {
                                state.reset = false;
                            }
                            cx.notify();
                        })
                    })
                    .into_any_element(),
            );
        }
        Some(
            ConfirmDialog::new("member-edit", crate::i18n::tr("server.editMemberProfile"))
                .description(name)
                .width(480.0)
                .body(body)
                .loading(busy)
                .confirm_disabled(loading || !dirty || !valid)
                .cancel_disabled(busy)
                .disabled_reason(crate::i18n::tr(if busy {
                    "settings.saving"
                } else if loading {
                    "profile.loadingServerProfile"
                } else {
                    "groupDM.noChanges"
                }))
                .confirm_label(crate::i18n::tr("common.save"))
                .on_confirm(move |_, _, cx| save.update(cx, |this, cx| this.save_member_edit(false, cx)))
                .on_cancel(move |_, _, cx| cancel.update(cx, |this, cx| this.dismiss_member_edit(cx)))
                .on_dismiss(move |_, cx| dismiss.update(cx, |this, cx| this.dismiss_member_edit(cx)))
                .into_any_element(),
        )
    }
}
