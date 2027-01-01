//! What a settings tab adds to the common panel layout. The layout itself never names a tab: it asks these hooks
//! and every tab answers (most tabs with nothing). A new tab only implements what it needs here.
use super::*;

impl Tab {
    /// Sections listed under the tab in the navigation; the layout follows the scroll position through them.
    pub(crate) fn sub_items(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Tab::Privacy => &PRIVACY_SUB_ITEMS,
            _ => &[],
        }
    }

    /// A picture shown in place of the tab's icon.
    pub(crate) fn icon_image(self) -> Option<&'static str> {
        match self {
            Tab::Subscription => Some("https://cdn.jubbio.com/badges/icons/1775103030899_nexus.png"),
            _ => None,
        }
    }
}

impl HomeView {
    /// Runs every frame before the page is built: derives the tab's "unsaved changes" state from its live editors.
    pub(super) fn settings_tab_sync(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == Tab::Profile {
            self.profile_sync_effect_access();
        }
        let dirty = match tab {
            Tab::Profile => self.settings.as_ref().and_then(|state| state.profile.as_ref()).map(|profile| {
                profile.display_name.read(cx).text() != profile.orig_display_name
                    || profile.bio.read(cx).text() != profile.orig_bio
                    || profile.pronouns.read(cx).text().trim() != profile.orig_pronouns
                    || profile.banner != profile.orig_banner
                    || profile.theme != profile.orig_theme
                    || profile.effects.dirty()
                    || profile.avatar_removed
                    || profile.avatar_upload.is_some()
                    || profile.banner_removed
                    || profile.banner_upload.is_some()
            }),
            Tab::ServerProfiles => self.settings.as_ref().and_then(|state| state.server_profile.as_ref()).map(|draft| {
                draft.guild.is_some()
                    && (draft.nickname.read(cx).text() != draft.orig_nickname
                        || draft.bio.read(cx).text() != draft.orig_bio
                        || draft.pronouns.read(cx).text().trim() != draft.orig_pronouns
                        || draft.theme != draft.orig_theme
                        || draft.files_changed())
            }),
            Tab::Privacy => {
                self.privacy_sync(cx);
                None
            }
            Tab::Connections => self.settings.as_mut().map(|state| {
                state.saving = state.sharing.saving();
                state.sharing.dirty()
            }),
            _ => None,
        };
        if let (Some(dirty), Some(state)) = (dirty, self.settings.as_mut()) {
            state.dirty = dirty;
        }
    }

    /// The card that sticks beside the page (`sticky top-6`, `top-[92px]` while the unsaved bar shows).
    pub(super) fn settings_tab_aside(&mut self, tab: Tab, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !matches!(tab, Tab::Profile | Tab::ServerProfiles) || !self.settings_profile_columns() {
            return None;
        }
        match tab {
            Tab::Profile => Some(self.profile_preview_card(cx)),
            _ => self.server_profile_sticky_preview(cx),
        }
    }

    /// Scroll-spy of a tab's sub-items: the last section whose top passed 30% of the viewport.
    
    /// Starts the async work a tab needs when it opens (data, editors); `epoch` drops answers for a tab already left.
    pub(super) fn settings_tab_fetch(&mut self, active: Tab, session: crate::C, epoch: u64, cx: &mut Context<Self>) {
        match active {
            Tab::Profile => {
                // Build the display-name + bio editors from the current user (React formData init).
                let (name, bio, pronouns) = self
                    .data()
                    .map(|d| {
                        let me = &d.me;
                        (me.display_name.clone().unwrap_or_default(), me.bio.clone().unwrap_or_default(), me.pronouns.clone().unwrap_or_default())
                    })
                    .unwrap_or_default();
                let name_input = cx.new(|cx| {
                    let mut input = crate::input::TextInput::new(
                        crate::i18n::tr("profile.displayNamePlaceholder"),
                        false,
                        cx,
                    )
                    .with_max_len(50)
                    .with_char_filter(|c| c.is_alphanumeric() || " ._-".contains(c));
                    input.set_text(&name, cx);
                    input
                });
                let status_input = cx.new(|cx| {
                    crate::input::TextInput::new(crate::i18n::tr("userProfileMenu.customStatusPlaceholder"), false, cx)
                        .with_max_len(128)
                        .with_text_size(12.0)
                });
                cx.subscribe(&status_input, |_, _, _: &crate::input::Edited, cx| cx.notify()).detach();
                cx.subscribe(&status_input, |this, _, _: &crate::input::Submit, cx| this.profile_status_submit(cx))
                    .detach();
                cx.subscribe(&status_input, |this, _, _: &crate::input::Cancel, cx| this.profile_status_cancel(cx))
                    .detach();
                let pronouns_input = crate::user_settings_profile::pronouns_input(&pronouns, cx);
                let bio_input = cx.new(|cx| {
                    let mut input = crate::input::TextInput::new(
                        crate::i18n::tr("profile.aboutMePlaceholder"),
                        false,
                        cx,
                    )
                    .with_multiline().with_max_len(500).with_max_bytes(2000);
                    input.set_text(&bio, cx);
                    input
                });
                let (banner, theme) = self
                    .data()
                    .map(|d| (d.me.banner_url.clone().unwrap_or_default(), d.me.profile_theme.clone().unwrap_or_default()))
                    .unwrap_or_default();
                if let Some(state) = self.settings.as_mut() {
                    state.profile = Some(ProfileDraft {
                        decorations: false,
                        effects: Default::default(),
                        display_name: name_input,
                        bio: bio_input,
                        pronouns: pronouns_input,
                        orig_display_name: name,
                        orig_bio: bio,
                        orig_pronouns: pronouns,
                        banner: banner.clone(),
                        orig_banner: banner,
                        theme: theme.clone(),
                        orig_theme: theme,
                        show_email: false,
                        avatar_removed: false,
                        avatar_upload: None,
                        avatar_preview: None,
                        banner_removed: false,
                        banner_upload: None,
                        banner_preview: None,
                        status_editing: false,
                        status_input,
                        status_emoji: String::new(),
                    });
                }
                self.settings_fetch_badges(session, cx);
            }
            Tab::ServerProfiles => {
                let draft = Self::server_profile_draft(cx);
                if let Some(state) = self.settings.as_mut() {
                    state.server_profile = Some(draft);
                }
                self.settings_fetch_badges(session, cx);
            }
            Tab::Connections => self.settings_fetch_connections(session, epoch, cx),
            Tab::Fuel => self.settings_fetch_fuel(cx),
            Tab::DeletedServers => self.settings_fetch_deleted(session, epoch, cx),
            Tab::WhatsNew => self.settings_fetch_whats_new(None, cx),
            Tab::Family => self.load_account_family(cx),
            Tab::Privacy => {
                let session2 = session.clone();
                if let Some(state) = self.settings.as_mut() {
                    state.privacy = Some(crate::home::Fetch::Loading);
                    state.privacy_draft = None;
                }
                let work = cx.background_spawn(async move {
                    let api = crate::app_api::AppApi::for_session(session, 0)?;
                    crate::rest::user::get_privacy_settings(&api)
                });
                cx.spawn(async move |this, cx| {
                    let result = work.await;
                    let _ = this.update(cx, |this, cx| {
                        if let Some(state) = this.settings.as_mut() {
                            if state.fetch_epoch != epoch {
                                return;
                            }
                            state.privacy = Some(match result {
                                Ok(resp) => crate::home::Fetch::Ready(resp),
                                Err(e) => crate::home::Fetch::Failed(e.message),
                            });
                        }
                        cx.notify();
                    });
                })
                .detach();
                self.settings_fetch_sessions(session2.clone(), epoch, cx);
                self.settings_fetch_devices(session2, epoch, cx);
            }
            Tab::Referrals => {
                self.settings_refresh_referral(cx);
                if self.settings.as_ref().is_some_and(|s| s.referral_refresh.is_none()) {
                    let task = cx.spawn(async move |this, cx| loop {
                        cx.background_executor().timer(std::time::Duration::from_secs(60)).await;
                        let keep = this.update(cx, |this, cx| {
                            let Some(state) = this.settings.as_ref() else { return false };
                            if state.active == Tab::Referrals { this.settings_refresh_referral(cx); }
                            true
                        }).unwrap_or(false);
                        if !keep { break; }
                    });
                    if let Some(state) = self.settings.as_mut() { state.referral_refresh = Some(task); }
                }
            }
            Tab::GameActivity => {
                self.game_search_new(cx);
                if let Some(state) = self.settings.as_mut() {
                    state.game_activity = Some(crate::home::Fetch::Loading);
                }
                let work = cx.background_spawn(async move {
                    let api = crate::app_api::AppApi::for_session(session, 0)?;
                    crate::rest::game_activity::get_settings(&api)
                });
                cx.spawn(async move |this, cx| {
                    let result = work.await;
                    let _ = this.update(cx, |this, cx| {
                        if let Ok(resp) = &result {
                            this.game_settings_loaded(resp.show_activity, resp.game_settings.clone(), cx);
                        }
                        if let Some(state) = this.settings.as_mut() {
                            if state.fetch_epoch != epoch {
                                return;
                            }
                            state.game_activity = Some(match result {
                                Ok(resp) => crate::home::Fetch::Ready(resp),
                                Err(e) => crate::home::Fetch::Failed(e.message),
                            });
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Tab::Voice => self.settings_fetch_voice_devices(epoch, cx),
            Tab::Subscription => self.fetch_optional_rewards(true, cx),
            _ => {}
        }
    }

    /// Reads the stored settings into the working copy of the tab.
    pub(super) fn settings_tab_load(&self, state: &mut SettingsState) {
        let settings = self.data().map(|data| data.me.settings.clone()).unwrap_or(serde_json::Value::Null);
        let pointer = |path: &str| settings.pointer(path).cloned().unwrap_or(serde_json::Value::Null);
        match state.active {
            Tab::Appearance => {
                let nav = pointer("/appearance/navigationLayout").as_str().unwrap_or("horizontal").to_owned();
                let font = match settings.pointer("/appearance/fontSize") {
                    Some(serde_json::Value::String(s)) => s.clone(),
                    _ => "medium".to_owned(),
                };
                let density = pointer("/appearance/messageDensity").as_str().unwrap_or("comfortable").to_owned();
                let theme = pointer("/appearance/theme").as_str().unwrap_or("dark").to_owned();
                let accent = match settings.pointer("/appearance/accentColor") {
                    Some(serde_json::Value::String(text)) if !text.is_empty() => Some(text.clone()),
                    Some(serde_json::Value::Number(number)) => Some(number.to_string()),
                    _ => None,
                };
                let color_mode = pointer("/appearance/colorMode").as_str().unwrap_or("dark").to_owned();
                let color_intensity = pointer("/appearance/colorIntensity").as_str().unwrap_or("vivid").to_owned();
                // React resets a custom theme when the Nexus subscription is gone.
                let (theme, accent, color_mode, color_intensity) = if theme == "custom" && !self.has_nexus() {
                    ("dark".to_owned(), None, "dark".to_owned(), "vivid".to_owned())
                } else {
                    (theme, accent, color_mode, color_intensity)
                };
                state.appearance = AppearanceDraft {
                    navigation_layout: nav.clone(),
                    font_size: font.clone(),
                    message_density: density.clone(),
                    theme: theme.clone(),
                    accent_color: accent.clone(),
                    color_mode: color_mode.clone(),
                    color_intensity: color_intensity.clone(),
                    original: AppearanceOriginal {
                        navigation_layout: nav,
                        font_size: font,
                        message_density: density,
                        theme,
                        accent_color: accent,
                        color_mode,
                        color_intensity,
                    },
                };
            }
            Tab::Developer => {
                let dev = pointer("/appearance/developerMode").as_bool().unwrap_or(false);
                let sug = crate::home_data::show_friend_suggestions(&settings);
                state.developer = DeveloperDraft {
                    effects: crate::profile_effects::enabled(),
                    orig_effects: crate::profile_effects::enabled(),
                    role_icon_autoplay: crate::profile_effects::role_icon_autoplay(),
                    orig_role_icon_autoplay: crate::profile_effects::role_icon_autoplay(),
                    developer_mode: dev,
                    show_friend_suggestions: sug,
                    orig_developer_mode: dev,
                    orig_show_friend_suggestions: sug,
                    auto_launch: None,
                };
            }
            Tab::LanguageTime => {
                let language = pointer("/appearance/language").as_str().unwrap_or("tr").to_owned();
                let clock = pointer("/appearance/clockFormat").as_str().unwrap_or("24h").to_owned();
                state.language_time = LanguageTimeDraft {
                    language: language.clone(),
                    clock_format: clock.clone(),
                    orig_language: language,
                    orig_clock_format: clock,
                };
            }
            Tab::Voice => {
                state.voice = crate::user_settings_voice::VoiceDraft::new(
                    crate::voice::prefs::Prefs::from_settings(&settings),
                );
            }
            Tab::Overlay => {
                state.overlay = crate::overlay::page::OverlayDraft::new(crate::overlay::prefs::Prefs::from_settings(&settings));
                state.overlay_capture = Default::default();
            }
            _ => {}
        }
    }

    /// Whether the tab has unsaved changes.
    pub(super) fn settings_tab_dirty(state: &SettingsState) -> bool {
        match state.active {
            Tab::Appearance => state.appearance.is_dirty(),
            Tab::Developer => state.developer.is_dirty(),
            Tab::LanguageTime => state.language_time.is_dirty(),
            Tab::Voice => state.voice.is_dirty(),
            Tab::Overlay => state.overlay.is_dirty(),
            Tab::Connections => state.sharing.dirty(),
            _ => false,
        }
    }

    /// Persists the tab (the save bar's Save button).
    pub(super) fn settings_tab_save(&mut self, session: crate::C, cx: &mut Context<Self>) {
        let Some(state) = self.settings.as_ref() else { return };
        match state.active {
            Tab::Connections => self.save_profile_sharing(cx),
            Tab::Appearance => {
                let d = state.appearance.clone();
                if !d.is_dirty() {
                    return;
                }
                let mut patch = AppearanceSettingsPatch::default();
                if d.navigation_layout != d.original.navigation_layout {
                    patch.navigation_layout = Some(d.navigation_layout.clone());
                }
                if d.font_size != d.original.font_size {
                    patch.font_size = Some(crate::rest::settings_model::FontSize::Preset(d.font_size.clone()));
                }
                if d.message_density != d.original.message_density {
                    patch.message_density = Some(d.message_density.clone());
                }
                if d.accent_color != d.original.accent_color {
                    patch.accent_color = Patch::Set(d.accent_color.clone());
                }
                if d.color_mode != d.original.color_mode {
                    patch.color_mode = Some(d.color_mode.clone());
                }
                if d.color_intensity != d.original.color_intensity {
                    patch.color_intensity = Some(d.color_intensity.clone());
                }
                // React sends only the changed fields: the picker already reset accent / mode / intensity in the
                // draft for a standard theme, and the server refuses those fields for accounts without Nexus.
                if d.theme != d.original.theme {
                    patch.theme = Some(d.theme.clone());
                }
                self.settings_persist_appearance(session, patch, cx);
            }
            Tab::Developer => {
                let d = &state.developer;
                if state.saving || !d.is_dirty() {
                    return;
                }
                let developer = (d.developer_mode != d.orig_developer_mode).then_some(d.developer_mode);
                let suggestions = (d.show_friend_suggestions != d.orig_show_friend_suggestions)
                    .then_some(d.show_friend_suggestions);
                if d.effects != d.orig_effects || d.role_icon_autoplay != d.orig_role_icon_autoplay {
                    if crate::profile_effects::set_preferences(d.effects, d.role_icon_autoplay).is_err() {
                        self.toast(crate::auth::ToastKind::Error, tr("settings.saveError").as_ref(), "", cx);
                        return;
                    }
                    if let Some(state) = self.settings.as_mut() {
                        state.developer.orig_effects = state.developer.effects;
                        state.developer.orig_role_icon_autoplay = state.developer.role_icon_autoplay;
                    }
                    self.settings_recompute_dirty();
                    self.invalidate_home_panes(cx);
                    cx.refresh_windows();
                    cx.notify();
                }
                if developer.is_some() || suggestions.is_some() {
                    self.settings_persist_developer(session, developer, suggestions, cx);
                }
            }
            Tab::LanguageTime => {
                let d = state.language_time.clone();
                if !d.is_dirty() {
                    return;
                }
                let mut patch = AppearanceSettingsPatch::default();
                if d.language != d.orig_language {
                    patch.language = Some(d.language.clone());
                }
                if d.clock_format != d.orig_clock_format {
                    patch.clock_format = Some(d.clock_format.clone());
                }
                self.settings_persist_language_time(session, patch, cx);
            }
            Tab::Profile => {
                if state.profile.is_none() {
                    return;
                }
                self.settings_save_profile(session, cx);
            }
            Tab::ServerProfiles => self.settings_save_server_profile(cx),
            Tab::Voice => self.settings_save_voice(cx),
            Tab::Overlay => self.settings_save_overlay(cx),
            Tab::Privacy => self.privacy_save(cx),
            _ => {}
        }
    }

    /// The body of the tab's page.
    pub(super) fn settings_tab_body(&mut self, active: Tab, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match active {
            Tab::Notifications => self.settings_notifications_page(_window, cx),
            Tab::Developer => self.settings_developer_page(_window, cx),
            Tab::Appearance => self.settings_appearance_page(_window, cx),
            Tab::LanguageTime => self.settings_language_time_page(_window, cx),
            Tab::Connections => self.settings_connections_page(cx),
            Tab::GameActivity => self.settings_game_activity_page(cx),
            // The web `ProfileSettings` renders the name style and badge visibility sections inside
            // the page (lines 1185 / 1188), and `PrivacySettings` the device list as its last
            // section; the three pages below are mounted there until their dedicated port.
            Tab::Profile => self.settings_profile_page(_window, cx),
            Tab::ServerProfiles => self.settings_server_profiles_page(_window, cx),
            Tab::Family => self.account_family_panel(cx),
            Tab::BlockedUsers => self.settings_blocked_page(cx),
            Tab::Privacy => self.settings_privacy_page(_window, cx),
            Tab::Referrals => self.settings_referral_page(_window, cx),
            Tab::Voice => self.settings_voice_page(_window, cx),
            Tab::Overlay => self.settings_overlay_page(cx),
            Tab::DeletedServers => self.settings_deleted_page(cx),
            Tab::WhatsNew => self.settings_whats_new_page(cx),
            Tab::Fuel => self.settings_fuel_page(cx),
            Tab::Subscription => self.settings_subscription_page(_window, cx),
        }
    }

    /// Throws away the tab's unsaved changes.
    pub(super) fn settings_tab_revert(&mut self, cx: &mut Context<Self>) {
        let active = self.settings.as_ref().map(|s| s.active);
        // Profile editors need `cx` to reset their text, so handle it outside the `state` borrow.
        if active == Some(Tab::Profile) {
            let reset = self
                .settings
                .as_ref()
                .and_then(|s| s.profile.as_ref())
                .map(|p| (p.display_name.clone(), p.bio.clone(), p.orig_display_name.clone(), p.orig_bio.clone(), p.pronouns.clone(), p.orig_pronouns.clone()));
            if let Some((name_input, bio_input, name, bio, pronouns_input, pronouns)) = reset {
                name_input.update(cx, |input, cx| input.set_text(&name, cx));
                bio_input.update(cx, |input, cx| input.set_text(&bio, cx));
                pronouns_input.update(cx, |input, cx| input.set_text(&pronouns, cx));
            }
            if let Some(profile) = self.settings.as_mut().and_then(|s| s.profile.as_mut()) {
                profile.banner = profile.orig_banner.clone();
                profile.theme = profile.orig_theme.clone();
                profile.effects.reset();
                profile.avatar_removed = false;
                profile.avatar_upload = None;
                profile.avatar_preview = None;
                profile.banner_removed = false;
                profile.banner_upload = None;
                profile.banner_preview = None;
            }
        } else if active == Some(Tab::Privacy) {
            self.privacy_revert();
        } else if active == Some(Tab::ServerProfiles) {
            self.settings_revert_server_profile(cx);
        } else if let Some(state) = self.settings.as_mut() {
            match state.active {
                Tab::Connections => state.sharing.revert(),
                Tab::Appearance => {
                    let o = state.appearance.original.clone();
                    crate::theme::apply(&o.theme, o.accent_color.clone().and_then(|hue| hue.parse().ok()), &o.color_mode, &o.color_intensity, crate::theme::system_is_light(cx.window_appearance()));
                    state.appearance.navigation_layout = o.navigation_layout;
                    if crate::theme::apply_font_size(&o.font_size) { cx.refresh_windows(); }
                    state.appearance.font_size = o.font_size;
                    state.appearance.message_density = o.message_density;
                    state.appearance.theme = o.theme;
                    state.appearance.accent_color = o.accent_color;
                    state.appearance.color_mode = o.color_mode;
                    state.appearance.color_intensity = o.color_intensity;
                }
                Tab::Developer => {
                    state.developer.effects = state.developer.orig_effects;
                    state.developer.role_icon_autoplay = state.developer.orig_role_icon_autoplay;
                    state.developer.developer_mode = state.developer.orig_developer_mode;
                    state.developer.show_friend_suggestions = state.developer.orig_show_friend_suggestions;
                }
                Tab::LanguageTime => {
                    state.language_time.language = state.language_time.orig_language.clone();
                    state.language_time.clock_format = state.language_time.orig_clock_format.clone();
                }
                _ => {}
            }
        }
        if active == Some(Tab::LanguageTime) {
            if let Some(state) = self.settings.as_ref() {
                if crate::i18n::set_language(&state.language_time.language) {
                    self.thaw_shell();
                    cx.refresh_windows();
                }
            }
        }
        if active == Some(Tab::Voice) {
            self.settings_revert_voice();
        }
        if active == Some(Tab::Overlay) {
            self.settings_revert_overlay();
        }
    }

    /// What a tab cleans up when the user moves to `next`.
    pub(super) fn settings_tab_leave(&mut self, next: Tab) {
        if let Some(state) = self.settings.as_mut() {
            if state.active == Tab::Connections && next != Tab::Connections {
                if state.sharing.saving() {
                    state.saving = false;
                }
                state.sharing = Default::default();
            }
        }
        if next != Tab::Developer {
            if let Some(state) = self.settings.as_mut() {
                state.developer_actions = None;
            }
        }
        let Some(state) = self.settings.as_ref() else { return };
        if state.active == Tab::Overlay && next != Tab::Overlay {
            if let Some(state) = self.settings.as_mut() {
                state.overlay_capture = Default::default();
            }
            return;
        }
        let leaving_voice = state.active == Tab::Voice && next != Tab::Voice;
        if leaving_voice {
            self.settings_stop_voice_mic_test();
            if let Some(state) = self.settings.as_mut() {
                state.voice_shortcut.capture = None;
                state.voice_shortcut.conflict = None;
            }
        }
    }
}
