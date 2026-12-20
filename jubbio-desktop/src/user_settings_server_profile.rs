//! The "Sunucu Profilleri" tab (web `user/settings/ServerProfileSettings.tsx`): the server select,
//! then for the chosen server the avatar, banner, theme, nickname, bio and reset sections on the left
//! (`space-y-8`) and the sticky 280px preview card on the right.
use super::{tr, HomeView};
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{div, img, prelude::*, px, AnyElement, Context, FontWeight, RenderImage, SharedString, Window};
use std::sync::Arc;

const CHANGE_SERVER_PROFILE: u64 = 17_592_186_044_416;
const NICKNAME_MAX: usize = 50;
const BIO_MAX: usize = 500;

/// `/^[a-zA-ZğüşıöçÄÜŞİÖÇ0-9\s._-]*$/`
fn nickname_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c.is_whitespace() || "ğüşıöçĞÜŞİÖÇ._-".contains(c)
}

/// A picked + cropped image waiting for the save: the file and its decoded preview.
pub struct Picked {
    pub file: (String, Vec<u8>),
    pub preview: Arc<RenderImage>,
}

/// Working copy of the server-profile page (React `profileData` / `originalData` and the file state).
pub struct ServerProfileDraft {
    pub guild: Option<String>,
    pub loading: bool,
    pub nickname: gpui::Entity<crate::input::TextInput>,
    pub bio: gpui::Entity<crate::input::TextInput>,
    pub pronouns: gpui::Entity<crate::input::TextInput>,
    pub orig_nickname: String,
    pub orig_bio: String,
    pub orig_pronouns: String,
    pub theme: String,
    pub orig_theme: String,
    /// The stored server avatar / banner of the chosen server.
    pub avatar: Option<String>,
    pub banner: Option<String>,
    pub avatar_upload: Option<Picked>,
    pub banner_upload: Option<Picked>,
    pub avatar_removed: bool,
    pub banner_removed: bool,
    /// The server select is open.
    /// The reset confirmation dialog is open.
    pub confirm_reset: bool,
}

impl ServerProfileDraft {
    /// React `isDirty` apart from the two text editors.
    pub fn files_changed(&self) -> bool {
        self.avatar_upload.is_some() || self.banner_upload.is_some() || self.avatar_removed || self.banner_removed
    }

    fn clear_files(&mut self) {
        self.avatar_upload = None;
        self.banner_upload = None;
        self.avatar_removed = false;
        self.banner_removed = false;
    }
}

fn separator() -> AnyElement {
    crate::ui::Separator::horizontal().color(alpha(Theme::surface_overlay(), 0.7)).into_any_element()
}

fn counter(len: usize, max: usize) -> impl IntoElement {
    let color = if len >= max {
        tw::red_400()
    } else if len * 100 >= max * 85 {
        tw::amber_400()
    } else {
        Theme::text_muted()
    };
    div().w_full().flex().justify_end().text_size(px(11.0)).line_height(px(16.5)).text_color(color).child(SharedString::from(format!("{len}/{max}")))
}

/// `Label` + the muted helper line of the avatar / banner sections (`mb-2`).
fn field_head(title: SharedString, desc: SharedString) -> AnyElement {
    div()
        .mb(px(8.0))
        .child(div().text_size(px(14.0)).line_height(px(19.25)).text_color(Theme::text_tertiary()).child(title))
        .child(div().mt(px(2.0)).text_size(px(12.0)).line_height(px(16.0)).text_color(Theme::text_muted()).child(desc))
        .into_any_element()
}

/// shadcn `Button variant="outline"` at `h-8 px-3 text-xs`.
fn outline_button(id: &'static str, label: SharedString) -> gpui::Stateful<gpui::Div> {
    crate::ui::Button::new(id, label).variant(crate::ui::ButtonVariant::Outline)
        .size(crate::ui::ButtonSize::Sm).into_div().text_size(px(12.0)).line_height(px(16.0))
}

impl HomeView {
    pub(crate) fn server_profile_draft(cx: &mut Context<Self>) -> ServerProfileDraft {
        let nickname = cx.new(|cx| {
            crate::input::TextInput::new(crate::i18n::tr("profile.serverNicknamePlaceholder"), false, cx)
                .with_max_len(NICKNAME_MAX)
                .with_char_filter(nickname_char)
        });
        let bio = cx.new(|cx| {
            crate::input::TextInput::new(crate::i18n::tr("profile.serverBioPlaceholder"), false, cx)
                .with_multiline().with_max_len(BIO_MAX).with_max_bytes(2000)
        });
        ServerProfileDraft {
            guild: None,
            loading: false,
            nickname,
            bio,
            orig_nickname: String::new(),
            orig_bio: String::new(),
            pronouns: crate::user_settings_profile::pronouns_input("", cx),
            orig_pronouns: String::new(),
            theme: String::new(),
            orig_theme: String::new(),
            avatar: None,
            banner: None,
            avatar_upload: None,
            banner_upload: None,
            avatar_removed: false,
            banner_removed: false,
            confirm_reset: false,
        }
    }

    /// `filteredServers`: the servers where the member may change their own profile.
    pub(crate) fn server_profile_guilds(&self) -> Vec<(String, String, Option<String>)> {
        let Some(data) = self.data() else { return Vec::new() };
        data.guilds
            .iter()
            .filter(|guild| self.guild_permission(&guild.id, CHANGE_SERVER_PROFILE))
            .map(|guild| (guild.id.clone(), guild.name.clone(), guild.avatar_url.clone()))
            .collect()
    }

    pub(crate) fn open_server_profile_settings(&mut self, guild: String, cx: &mut Context<Self>) {
        self.open_settings(cx);
        self.settings_select_tab(crate::user_settings::Tab::ServerProfiles, cx);
        if self.guild_permission(&guild, CHANGE_SERVER_PROFILE) {
            self.settings_pick_server_profile(guild, cx);
        }
    }

    /// Loads the user's profile of `guild` into the editors (React effect on `selectedGuildId`).
    pub(crate) fn settings_pick_server_profile(&mut self, guild: String, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_mut() else { return };
        if state.saving { return; }
        let Some(draft) = state.server_profile.as_mut() else { return };
        state.profile_dialog = None;
        draft.guild = Some(guild.clone());
        draft.loading = true;
        draft.clear_files();
        state.dirty = false;
        state.fetch_epoch += 1;
        let epoch = state.fetch_epoch;
        let Some(data) = self.data() else { return };
        let (session, user) = (data.session.clone(), data.me.id.to_string());
        let target = guild.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::guilds::get_server_profile(&api, &target, &user)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.settings.as_mut().filter(|state| state.fetch_epoch == epoch) else { return };
                let Some(draft) = state.server_profile.as_mut().filter(|draft| draft.guild.as_deref() == Some(guild.as_str())) else { return };
                draft.loading = false;
                match result {
                    Ok(detail) => {
                        let profile = detail.server_profile;
                        draft.orig_theme = profile.as_ref().and_then(|p| p.profile_theme.clone()).unwrap_or_default();
                        draft.theme.clone_from(&draft.orig_theme);
                        draft.avatar = profile.as_ref().and_then(|p| p.avatar_url.clone()).filter(|u| !u.is_empty());
                        draft.banner = profile.as_ref().and_then(|p| p.banner_url.clone()).filter(|u| !u.is_empty());
                        draft.orig_nickname = profile.as_ref().and_then(|p| p.nickname.clone()).unwrap_or_default();
                        draft.orig_bio = profile.as_ref().and_then(|p| p.bio.clone()).unwrap_or_default();
                        draft.orig_pronouns = profile.as_ref().and_then(|p| p.pronouns.clone()).unwrap_or_default();
                        draft.pronouns.update(cx, |input, cx| input.set_text(&draft.orig_pronouns, cx));
                        let (nickname, bio) = (draft.nickname.clone(), draft.bio.clone());
                        let (nick_text, bio_text) = (draft.orig_nickname.clone(), draft.orig_bio.clone());
                        nickname.update(cx, |input, cx| input.set_text(&nick_text, cx));
                        bio.update(cx, |input, cx| input.set_text(&bio_text, cx));
                    }
                    Err(_) => {
                        draft.guild = None;
                        this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("profile.serverProfileLoadError"), "", cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// React `save()`: only the changed fields go out; the response becomes the new original.
    pub(crate) fn settings_save_server_profile(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_ref() else { return };
        if state.saving { return; }
        let instance = state.page_instance;
        let Some(draft) = state.server_profile.as_ref() else { return };
        let Some(guild) = draft.guild.clone() else { return };
        if !self.moderation_allows(crate::moderation_ui::Action::ProfileEdit, Some(&guild)) {
            self.open_moderation_dialog(cx);
            return;
        }
        let (nickname, bio) = (draft.nickname.read(cx).text().to_owned(), draft.bio.read(cx).text().to_owned());
        let pronouns = draft.pronouns.read(cx).text().to_owned();
        if draft.loading || (draft.theme != draft.orig_theme && !self.has_nexus()) { return; }
        let theme = draft.theme.clone();
        let upload = |picked: &Picked| crate::rest::Upload {
            file_name: picked.file.0.clone(),
            content_type: "image/png".into(),
            bytes: picked.file.1.clone(),
        };
        let mut payload = crate::rest::guilds::UpdateServerProfilePayload {
            nickname: (nickname != draft.orig_nickname).then(|| nickname.clone()),
            bio: (bio != draft.orig_bio).then(|| bio.clone()),
            pronouns: (pronouns.trim() != draft.orig_pronouns).then(|| pronouns.trim().to_owned()),
            profile_theme: (theme != draft.orig_theme).then(|| theme.clone()),
            ..Default::default()
        };
        if draft.avatar_removed && draft.avatar.is_some() {
            payload.avatar_url = Some(String::new());
        } else if let Some(picked) = &draft.avatar_upload {
            payload.avatar = Some(upload(picked));
        }
        if draft.banner_removed && draft.banner.is_some() {
            payload.banner_url = Some(String::new());
        } else if let Some(picked) = &draft.banner_upload {
            payload.banner = Some(upload(picked));
        }
        if payload.nickname.is_none()
            && payload.bio.is_none()
            && payload.pronouns.is_none()
            && payload.profile_theme.is_none()
            && payload.avatar.is_none()
            && payload.banner.is_none()
            && payload.avatar_url.is_none()
            && payload.banner_url.is_none()
        {
            return;
        }
        let Some(data) = self.data() else { return };
        let owner = data.me.id;
        let generation = self.realtime.generation;
        let (session, user) = (data.session.clone(), data.me.id.to_string());
        if let Some(state) = self.settings.as_mut() {
            state.saving = true;
        }
        let target = guild.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::guilds::update_server_profile(&api, &target, &user, &payload)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.data().map(|d| d.me.id) != Some(owner) || this.realtime.generation != generation { return; }
                if result.is_ok() {
                    this.stores.profiles.invalidate_member(owner, &guild);
                }
                let mut failed = false;
                if let Some(state) = this.settings.as_mut().filter(|s| s.page_instance == instance) {
                    state.saving = false;
                    match &result {
                        Ok(response) => {
                            if let Some(draft) = state.server_profile.as_mut().filter(|draft| draft.guild.as_deref() == Some(guild.as_str())) {
                                let profile = &response.server_profile;
                                draft.orig_nickname = profile.nickname.clone().unwrap_or_default();
                                draft.orig_bio = profile.bio.clone().unwrap_or_default();
                                draft.orig_pronouns = profile.pronouns.clone().unwrap_or_default();
                                if draft.pronouns.read(cx).text() == pronouns {
                                    draft.pronouns.update(cx, |input, cx| input.set_text(&draft.orig_pronouns, cx));
                                }
                                draft.orig_theme = profile.profile_theme.clone().unwrap_or_default();
                                if draft.theme == theme {
                                    draft.theme.clone_from(&draft.orig_theme);
                                }
                                if draft.nickname.read(cx).text() == nickname {
                                    draft.nickname.update(cx, |input, cx| input.set_text(&draft.orig_nickname, cx));
                                }
                                if draft.bio.read(cx).text() == bio {
                                    draft.bio.update(cx, |input, cx| input.set_text(&draft.orig_bio, cx));
                                }
                                draft.avatar = profile.avatar_url.clone().filter(|u| !u.is_empty());
                                draft.banner = profile.banner_url.clone().filter(|u| !u.is_empty());
                                draft.clear_files();
                            }
                            state.dirty = false;
                        }
                        Err(_) => failed = true,
                    }
                }
                if failed {
                    this.toast(crate::auth::ToastKind::Error, tr("settings.saveError").as_ref(), "", cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Revert (React `reset()`): the editors and the file state go back to the loaded values.
    pub(crate) fn settings_revert_server_profile(&mut self, cx: &mut Context<Self>) {
        let reset = self.settings.as_mut().and_then(|s| s.server_profile.as_mut()).map(|d| {
            d.clear_files();
            d.theme.clone_from(&d.orig_theme);
            (d.nickname.clone(), d.bio.clone(), d.orig_nickname.clone(), d.orig_bio.clone(), d.pronouns.clone(), d.orig_pronouns.clone())
        });
        if let Some((nickname, bio, nick_text, bio_text, pronouns, pronouns_text)) = reset {
            pronouns.update(cx, |input, cx| input.set_text(&pronouns_text, cx));
            nickname.update(cx, |input, cx| input.set_text(&nick_text, cx));
            bio.update(cx, |input, cx| input.set_text(&bio_text, cx));
        }
    }

    /// React `showResetDialog` confirm: removes the server profile and empties the editors.
    fn settings_reset_server_profile(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_ref().filter(|s| !s.saving) else { return };
        let instance = state.page_instance;
        let Some(guild) = self.settings.as_ref().and_then(|s| s.server_profile.as_ref()).and_then(|d| d.guild.clone()) else { return };
        if !self.guard_moderation(crate::moderation_ui::Action::ProfileEdit, Some(&guild), cx) { return; }
        let Some(data) = self.data() else { return };
        let owner = data.me.id;
        let generation = self.realtime.generation;
        let (session, user) = (data.session.clone(), data.me.id.to_string());
        if let Some(state) = self.settings.as_mut() {
            state.saving = true;
        }
        let target = guild.clone();
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::guilds::delete_server_profile(&api, &target, &user).map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let ok = work.await.is_ok();
            let _ = this.update(cx, |this, cx| {
                if this.data().map(|d| d.me.id) != Some(owner) || this.realtime.generation != generation { return; }
                if let Some(state) = this.settings.as_mut().filter(|s| s.page_instance == instance) {
                    state.saving = false;
                    if ok {
                        state.dirty = false;
                        if let Some(draft) = state.server_profile.as_mut().filter(|draft| draft.guild.as_deref() == Some(guild.as_str())) {
                            draft.clear_files();
                            draft.avatar = None;
                            draft.banner = None;
                            draft.orig_nickname.clear();
                            draft.orig_bio.clear();
                            draft.orig_pronouns.clear();
                            draft.pronouns.update(cx, |input, cx| input.set_text("", cx));
                            draft.theme.clear();
                            draft.orig_theme.clear();
                            let (nickname, bio) = (draft.nickname.clone(), draft.bio.clone());
                            nickname.update(cx, |input, cx| input.set_text("", cx));
                            bio.update(cx, |input, cx| input.set_text("", cx));
                        }
                    }
                }
                if ok {
                    this.stores.profiles.invalidate_member(owner, &guild);
                    this.toast(crate::auth::ToastKind::Success, crate::i18n::tr("profile.serverProfileResetSuccess"), "", cx);
                } else {
                    this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("profile.serverProfileLoadError"), "", cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The 32px `rounded-lg` server icon: the picture, or the indigo gradient with the initial.
    /// The picture of a server for the kit's Select options (the same look as [`Self::server_icon`]).
    pub(crate) fn server_leading(&mut self, url: Option<&str>, name: &str, cx: &mut Context<Self>) -> crate::ui::SelectLeading {
        match url.filter(|u| u.starts_with("http")).and_then(|u| self.images.get(u, 32, cx)) {
            Some(image) => crate::ui::SelectLeading::Picture { image, radius: Some(8.0), size: 32.0 },
            None => crate::ui::SelectLeading::Letter {
                text: SharedString::from(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()),
                radius: Some(8.0),
                size: 32.0,
                gradient: true,
            },
        }
    }

    pub(crate) fn settings_server_profiles_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(draft) = self.settings.as_ref().and_then(|s| s.server_profile.as_ref()) else {
            return div().into_any_element();
        };
        let (selected, loading) = (draft.guild.clone(), draft.loading);
        let pronouns_input = draft.pronouns.clone();
        let (nickname, bio) = (draft.nickname.clone(), draft.bio.clone());
        let (server_avatar, server_banner) = (draft.avatar.clone(), draft.banner.clone());
        let (avatar_removed, banner_removed) = (draft.avatar_removed, draft.banner_removed);
        let avatar_pick = draft.avatar_upload.as_ref().map(|p| p.preview.clone());
        let banner_pick = draft.banner_upload.as_ref().map(|p| p.preview.clone());
        let confirm_reset = draft.confirm_reset;
        let (own_name, own_avatar) = self
            .data()
            .map(|data| {
                let me = &data.me;
                (
                    me.display_name.clone().filter(|name| !name.is_empty()).unwrap_or_else(|| me.username.clone()),
                    me.avatar_url.clone(),
                )
            })
            .unwrap_or_default();
        let selected_guild = self.data().and_then(|data| {
            let id = selected.as_deref()?;
            let guild = data.guilds.iter().find(|guild| guild.id == id)?;
            self.guild_permission(id, CHANGE_SERVER_PROFILE)
                .then(|| (guild.id.clone(), guild.name.clone(), guild.avatar_url.clone()))
        });
        let guilds = self.server_profile_guilds();
        let has_eligible_guild = selected_guild.is_some() || !guilds.is_empty();
        let selected_name = selected_guild.as_ref().map(|(_, name, _)| name.clone()).unwrap_or_default();

        // No eligible server: the centred ghost card instead of the editor.
        if !has_eligible_guild {
            return div()
                .w_full()
                .flex()
                .flex_col()
                .child(crate::ui::SectionHeader::new(tr("profile.serverProfiles")).icon("icons/solar-server-bold-duotone.svg").description_opt(Some(tr("profile.serverProfilesDesc")).filter(|d| !d.is_empty())).mb(8.0).desc_gap(2.0).element())
                .child(
                    div()
                        .w_full()
                        .rounded(px(8.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(alpha(Theme::surface_overlay(), 0.4))
                        .overflow_hidden()
                        .p(px(48.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(div().mb(px(16.0)).child(icon("icons/solar-ghost-bold-duotone.svg", 64.0, Theme::text_muted())))
                        .child(
                            div()
                                .mb(px(8.0))
                                .text_size(px(18.0))
                                .line_height(px(28.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_secondary())
                                .child(tr("profile.noServers")),
                        )
                        .child(
                            div()
                                .max_w(px(448.0))
                                .text_center()
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .text_color(Theme::text_tertiary())
                                .child(tr("profile.noServersDesc")),
                        ),
                )
                .into_any_element();
        }

        // ---- the select: the kit's, with the server pictures and the description line under each name ----
        let desc = tr("profile.serverProfilesDesc");
        let mut trigger = crate::ui::Select::new("server-profile-select", selected_guild.as_ref().map(|(id, _, _)| SharedString::from(id.clone())))
            .full_width()
            .hints_in_field()
            .placeholder(tr("profile.selectServer"));
        for (id, name, avatar) in &guilds {
            let visual = self.server_leading(avatar.as_deref(), name, cx);
            trigger = trigger.option(id.clone(), name.clone()).option_visual(visual).option_hint(desc.clone());
        }
        let trigger = trigger.on_change({
            let view = cx.entity();
            move |value, _, cx| {
                let guild = value.to_string();
                view.update(cx, |this, cx| this.settings_pick_server_profile(guild, cx));
            }
        });
        let select_section = div().w_full().min_w_0().flex().flex_col()
            .child(crate::ui::SectionHeader::new(tr("profile.serverProfiles")).icon("icons/solar-server-bold-duotone.svg").description_opt(Some(tr("profile.serverProfilesDesc")).filter(|d| !d.is_empty())).mb(8.0).desc_gap(2.0).element())
            .child(trigger);

        // ---- avatar ----
        let avatar_section = {
            let block = crate::user_settings::page::cull(window, cx, "server-profile-avatar");
            let body = block.visible.then(|| {
            let own_avatar_url = own_avatar.as_deref().filter(|u| u.starts_with("http")).map(str::to_owned);
            let stored_avatar = if avatar_removed { None } else { server_avatar.clone() };
            let avatar_face: AnyElement = if let Some(preview) = avatar_pick.clone() {
                img(preview).absolute().inset_0().size_full().rounded(px(16.0)).object_fit(gpui::ObjectFit::Cover).into_any_element()
            } else if let Some(image) = stored_avatar.as_deref().filter(|u| u.starts_with("http")).and_then(|u| self.images.get(u, 80, cx)) {
                img(image).absolute().inset_0().size_full().rounded(px(16.0)).object_fit(gpui::ObjectFit::Cover).into_any_element()
            } else if let Some(image) = own_avatar_url.as_deref().and_then(|u| self.images.get(u, 80, cx)) {
                div()
                    .absolute()
                    .inset_0()
                    .rounded(px(16.0))
                    .opacity(0.4)
                    .child(img(image).size_full().rounded(px(16.0)).object_fit(gpui::ObjectFit::Cover))
                    .into_any_element()
            } else {
                div()
                    .text_size(px(18.0))
                    .line_height(px(28.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(own_name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()))
                    .into_any_element()
            };
            let has_avatar = avatar_pick.is_some() || (stored_avatar.is_some());
            let avatar_section = div().w_full()
                .child(field_head(tr("profile.serverAvatar"), tr("profile.serverAvatarDesc")))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .child(
                            div()
                                .id("server-avatar-pick")
                                .group("server-avatar")
                                .relative()
                                .size(px(80.0))
                                .flex_none()
                                .rounded(px(16.0))
                                .overflow_hidden()
                                .bg(alpha(Theme::surface_overlay(), 0.6))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .child(avatar_face)
                                .child(
                                    div()
                                        .absolute()
                                        .inset_0()
                                        .rounded(px(16.0))
                                        .flex()
                                        .flex_col()
                                        .items_center()
                                        .justify_center()
                                        .gap(px(4.0))
                                        .bg(alpha(tw::black(), 0.5))
                                        .opacity(0.0)
                                        .group_hover("server-avatar", |s| s.opacity(1.0))
                                        .child(icon("icons/lucide-camera.svg", 20.0, tw::white()))
                                        .child(
                                            div()
                                                .text_size(px(10.0))
                                                .line_height(px(15.0))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(alpha(tw::white(), 0.8))
                                                .child(tr("profile.change")),
                                        ),
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.server_profile_choose_file(true, cx))),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    outline_button("server-avatar-change", tr("profile.changeImage"))
                                        .on_click(cx.listener(|this, _, _, cx| this.server_profile_choose_file(true, cx))),
                                )
                                .children(has_avatar.then(|| {
                                    div()
                                        .id("server-avatar-remove")
                                        .h(px(32.0))
                                        .px(px(12.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(6.0))
                                        .border_1()
                                        .when(Theme::is_dark(), |d| d.border_raised())
                                        .border_color(alpha(tw::red_400(), if Theme::is_dark() { 0.32 } else { 0.2 }))
                                        .bg(alpha(tw::red_500(), 0.1))
                                        .hover(|s| s.bg(alpha(tw::red_500(), 0.15)).border_color(alpha(tw::red_400(), if Theme::is_dark() { 0.5 } else { 0.3 })))
                                        .cursor_pointer()
                                        .text_size(px(12.0))
                                        .line_height(px(16.0))
                                        .text_color(tw::red_400())
                                        .child(tr("profile.remove"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(draft) = this.settings.as_mut().and_then(|s| s.server_profile.as_mut()) {
                                                draft.avatar_upload = None;
                                                draft.avatar_removed = true;
                                            }
                                            cx.notify();
                                        }))
                                })),
                        ),
                );

            // ---- banner (`aspect-16/6`, dashed) ----
                avatar_section.into_any_element()
            });
            block.wrap(body)
        };
        let banner_section = {
            let block = crate::user_settings::page::cull(window, cx, "server-profile-banner");
            let body = block.visible.then(|| {
            let stored_banner = if banner_removed { None } else { server_banner.clone() };
            let banner_image: Option<AnyElement> = if let Some(preview) = banner_pick.clone() {
                Some(img(preview).absolute().inset_0().size_full().rounded(px(15.0)).object_fit(gpui::ObjectFit::Cover).into_any_element())
            } else {
                stored_banner
                    .as_deref()
                    .filter(|u| u.starts_with("http"))
                    .and_then(|u| self.images.get_cover(u, 720, 270, cx))
                    .map(|image| img(image).absolute().inset_0().size_full().rounded(px(15.0)).object_fit(gpui::ObjectFit::Cover).into_any_element())
            };
            let has_banner_value = banner_pick.is_some() || stored_banner.is_some();
            let mut banner_box = div()
                .id("server-banner-box")
                .group("server-banner")
                .relative()
                .w_full()
                .rounded(px(16.0))
                .border_1()
                .border_dashed()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_overlay(), 0.4))
                .overflow_hidden();
            if has_banner_value {
                banner_box.style().aspect_ratio = Some(16.0 / 6.0);
            }
            let banner_box = match banner_image {
                Some(image) => banner_box.child(image).child(
                    div()
                        .absolute()
                        .top(px(8.0))
                        .right(px(8.0))
                        .p(px(6.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .rounded(px(8.0))
                        .bg(alpha(tw::black(), 0.6))
                        .child(
                            div()
                                .id("server-banner-change")
                                .h(px(28.0))
                                .px(px(10.0))
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(alpha(tw::white(), 0.2))
                                .bg(alpha(tw::white(), 0.2))
                                .hover(|s| s.bg(alpha(tw::white(), 0.3)).border_color(alpha(tw::white(), 0.3)))
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(tw::white())
                                .child(icon("icons/lucide-camera.svg", 16.0, tw::white()))
                                .child(tr("profile.change"))
                                .on_click(cx.listener(|this, _, _, cx| this.server_profile_choose_file(false, cx))),
                        )
                        .children(has_banner_value.then(|| {
                            div()
                                .id("server-banner-remove")
                                .h(px(28.0))
                                .px(px(8.0))
                                .flex()
                                .items_center()
                                .rounded(px(6.0))
                                .hover(|s| s.bg(alpha(tw::white(), 0.15)))
                                .cursor_pointer()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(alpha(tw::white(), 0.8))
                                .child(tr("profile.remove"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(draft) = this.settings.as_mut().and_then(|s| s.server_profile.as_mut()) {
                                        draft.banner_upload = None;
                                        draft.banner_removed = true;
                                    }
                                    cx.notify();
                                }))
                        })),
                ),
                None => banner_box.child(
                    div()
                        .id("server-banner-upload")
                        .when(has_banner_value, |placeholder| placeholder.absolute().inset_0())
                        .w_full()
                        .px(px(12.0))
                        .py(px(8.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(6.0))
                        .text_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.3)))
                        .child(icon("icons/lucide-image-up.svg", 32.0, Theme::text_muted()))
                        .child(div().text_size(px(14.0)).line_height(px(20.0)).text_color(Theme::text_muted()).child(tr("profile.coverUploadHint")))
                        .child(div().text_size(px(11.0)).line_height(px(16.5)).text_color(Theme::text_muted()).child(tr("profile.coverRecommended")))
                        .on_click(cx.listener(|this, _, _, cx| this.server_profile_choose_file(false, cx))),
                ),
            };
            let banner_section = div().w_full().min_w_0().flex().flex_col()
                .child(field_head(tr("profile.serverBanner"), tr("profile.serverBannerDesc")))
                .child(banner_box);

            // ---- nickname / bio ----
                banner_section.into_any_element()
            });
            block.wrap(body)
        };
        let nickname_len = nickname.read(cx).text().chars().count();
        let bio_len = bio.read(cx).text().chars().count();
        let nickname_section = {
            let block = crate::user_settings::page::cull(window, cx, "server-profile-nickname");
            let body = block.visible.then(|| {
            let nickname_section = div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(crate::ui::Field::new("server-profile-nickname", &nickname).label(tr("profile.serverNickname")).label_color(Theme::text_tertiary()).box_height(48.0))
                .child(counter(nickname_len, NICKNAME_MAX));
                nickname_section.into_any_element()
            });
            block.wrap(body)
        };
        let bio_section = {
            let block = crate::user_settings::page::cull(window, cx, "server-profile-bio");
            let body = block.visible.then(|| {
            let bio_section = div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(crate::ui::BioEditor::new("server-profile-bio", &bio).label(tr("profile.serverBio")))
                .child(counter(bio_len, BIO_MAX));

            // ---- danger zone ----
                bio_section.into_any_element()
            });
            block.wrap(body)
        };
        let danger_section = {
            let block = crate::user_settings::page::cull(window, cx, "server-profile-danger");
            let body = block.visible.then(|| {
            let danger_section = div().w_full()
                .child(
                    div()
                        .mb(px(12.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, tw::red_400()))
                                .child(
                                    div()
                                        .text_size(px(16.0))
                                        .line_height(px(22.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(tw::red_300())
                                        .child(tr("profile.dangerZone")),
                                ),
                        )
                        .child(
                            div()
                                .mt(px(2.0))
                                .text_size(px(14.0))
                                .line_height(px(19.25))
                                .text_color(Theme::text_muted())
                                .child(tr("profile.dangerZoneDesc")),
                        ),
                )
                .child(
                    div()
                        .w_full()
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(alpha(tw::red_500(), 0.2))
                        .bg(alpha(tw::red_500(), 0.1))
                        .overflow_hidden()
                        .child(
                            div()
                                .id("server-profile-reset")
                                .w_full()
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .px(px(16.0))
                                .py(px(12.0))
                                .cursor_pointer()
                                .hover(|style| style.bg(alpha(tw::red_500(), 0.15)))
                                .child(
                                    div()
                                        .size(px(32.0))
                                        .flex_none()
                                        .rounded(px(8.0))
                                        .bg(alpha(tw::red_500(), 0.2))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 16.0, tw::red_400())),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(15.0))
                                                .line_height(px(22.5))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(tw::red_200())
                                                .child(tr("profile.resetServerProfile")),
                                        )
                                        .child(
                                            div()
                                                .mt(px(2.0))
                                                .text_size(px(13.0))
                                                .line_height(px(19.5))
                                                .text_color(tw::red_400())
                                                .child(tr("profile.resetServerProfileDesc")),
                                        ),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(draft) = this.settings.as_mut().and_then(|state| state.server_profile.as_mut()) {
                                        draft.confirm_reset = true;
                                    }
                                    cx.notify();
                                })),
                        ),
                );
                danger_section.into_any_element()
            });
            block.wrap(body)
        };

        let theme_section = {
            let block = crate::user_settings::page::cull(window, cx, "server-profile-theme");
            let body = block.visible.then(|| self.profile_theme_section(cx));
            block.wrap_isolated(body)
        };
        let scroll_handle = self.settings.as_ref().map(|s| s.content_scroll.clone()).unwrap_or_default();
        let columns = self.settings_profile_columns();
        let editor = div()
            .w_full()
            .flex_none()
            .flex()
            .when(columns, |page| page.grid().grid_cols(3))
            .gap(px(32.0))
            .items_start()
            .child(
                super::page::page()
                    .column(move |column| column.flex_1().when(columns, |column| column.col_span(2)).min_w_0())
                    .child(separator())
                    .culled(avatar_section)
                    .child(separator())
                    .child(div().w_full().min_w_0().flex().flex_col().gap(px(16.0))
                        .child(banner_section).child(separator()).child(theme_section).child(separator()).child(nickname_section)
                        .child(crate::user_settings_profile::pronouns_field(&pronouns_input, true, cx)))
                    .culled(bio_section)
                    .child(separator())
                    .culled(danger_section),
            )
            .when(columns, |page| page.child(crate::ui::setting_panel::aside_spacer(&scroll_handle)));

        let confirm = confirm_reset.then(|| {
            let title = tr("profile.resetServerProfile");
            crate::ui::ConfirmDialog::new("server-profile-reset-confirm", title)
                .description(tr("profile.serverProfileResetConfirm"))
                .subtitle(SharedString::from(selected_name.clone()))
                .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
                .confirm_label(tr("profile.reset"))
                .danger()
                .loading(self.settings.as_ref().is_some_and(|state| state.saving))
                .on_cancel(cx.listener(|this, _, _, cx| {
                    if let Some(draft) = this.settings.as_mut().and_then(|state| state.server_profile.as_mut()) {
                        draft.confirm_reset = false;
                    }
                    cx.notify();
                }))
                .on_confirm(cx.listener(|this, _, _, cx| {
                    if let Some(draft) = this.settings.as_mut().and_then(|state| state.server_profile.as_mut()) {
                        draft.confirm_reset = false;
                    }
                    this.settings_reset_server_profile(cx);
                }))
        });

        div()
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .child(select_section)
            .when(loading, |page| {
                page.child(
                    div()
                        .w_full()
                        .py(px(32.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .child(crate::ui::spinner("server-profile-loading", 16.0, Theme::text_tertiary()))
                        .child(div().text_size(px(14.0)).line_height(px(20.0)).text_color(Theme::text_tertiary()).child(tr("profile.loadingServerProfile"))),
                )
            })
            .when(selected.is_some() && !loading, |page| page.child(editor))
            .children(confirm)
            .into_any_element()
    }

    /// The sticky preview card of the open server profile (`None` until a server is loaded).
    pub(crate) fn server_profile_sticky_preview(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let draft = self.settings.as_ref()?.server_profile.as_ref()?;
        if draft.guild.is_none() || draft.loading {
            return None;
        }
        let palette = crate::profile_theme::Palette::new(self.edited_profile_theme());
        let nickname = draft.nickname.read(cx).text().trim().to_owned();
        let bio = draft.bio.read(cx).text().trim().to_owned();
        let typed = draft.pronouns.read(cx).text().trim();
        let pronouns = if typed.is_empty() {
            self.data()?.me.pronouns.clone().unwrap_or_default()
        } else {
            typed.to_owned()
        };
        let avatar_pick = draft.avatar_upload.as_ref().map(|p| p.preview.clone());
        let banner_pick = draft.banner_upload.as_ref().map(|p| p.preview.clone());
        let server_avatar = if draft.avatar_removed { None } else { draft.avatar.clone() };
        let server_banner = if draft.banner_removed { None } else { draft.banner.clone() };
        let (own_name, own_username, own_avatar, own_banner) = self
            .data()
            .map(|data| {
                let me = &data.me;
                (
                    me.display_name.clone().filter(|name| !name.is_empty()).unwrap_or_else(|| me.username.clone()),
                    me.username.clone(),
                    me.avatar_url.clone(),
                    me.banner_url.clone(),
                )
            })
            .unwrap_or_default();
        let name = if nickname.is_empty() { own_name.clone() } else { nickname };
        let letters = own_name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();

        let cover = self.profile_preview_cover(server_banner.or(own_banner).as_deref(), banner_pick.as_ref(), cx);

        // Avatar: `size-17 ring-5 ring-surface-raised border`, with the presence badge.
        let face: AnyElement = if let Some(preview) = avatar_pick {
            img(preview).size_full().rounded_full().object_fit(gpui::ObjectFit::Cover).into_any_element()
        } else {
            let url = server_avatar.or(own_avatar);
            self.avatar(url.as_deref(), &letters, 60.0, 18.0, cx)
        };
        let raised = palette.at(0.4).raised;
        let status_value = self.status;
        let avatar = div()
            .relative()
            .flex_none()
            .child(
                div()
                    .size(px(68.0))
                    .rounded_full()
                    .border_4()
                    .border_color(raised)
                    .bg(Theme::surface_overlay())
                    .overflow_hidden()
                    .child(face),
            )
            .child(
                div()
                    .absolute()
                    .bottom(px(-4.0))
                    .right(px(-4.0))
                    .child(crate::ui::presence::presence_badge(status_value as i32, false, 24.0, 5.0, raised)),
            );

        let bio_el = (!bio.is_empty()).then(|| {
            div().px(px(16.0)).pb(px(12.0)).child(
                div().max_h(px(48.0)).overflow_hidden().child(crate::chat::text::pre_line(
                    self,
                    cx,
                    "server-profile-preview-bio",
                    &crate::server_settings::decode_entities(&bio),
                    crate::chat::text::Style { size: 12.0, color: palette.at(0.9).soft, flat_headers: true, ..crate::chat::text::Style::body() },
                    16.0,
                )),
            )
        });
        Some(crate::ui::setting_panel::preview_card(
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(cover)
                .child(
                    div()
                        .px(px(16.0))
                        .pb(px(12.0))
                        .child(div().mt(px(-40.0)).flex().child(avatar))
                        .child(
                            div()
                                .mt(px(12.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(14.0))
                                        .line_height(px(20.0))
                                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                        .text_color(palette.at(0.67).ink)
                                        .child(SharedString::from(name)),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(12.0))
                                        .line_height(px(16.0))
                                        .text_color(palette.at(0.76).soft)
                                        .child(SharedString::from(format!("@{own_username}"))),
                                )
                                .children(crate::profile_theme::pronouns(Some(&pronouns), palette.at(0.76).ink)),
                        )
                        .children(self.profile_preview_badges(&palette)),
                )
                .children(bio_el),
            &palette,
        ))
    }
}
