//! Owner-only preferences are rendered in the settings section they affect.
//! General and Community use the shared save bar. The invite widget has its own draft.
use super::*;
use crate::server_settings_invites::WidgetDraft;
use crate::theme::{alpha, tw};
use crate::ui::{icon, Field, SectionHeader, Select, SwitchCard};
use gpui::FontWeight;
use PreferenceChange::*;

const MANUAL: &str = "!manual";

impl HomeView {
    /// A hidden draft must not keep the shared save bar alive or reappear
    /// after ownership returns. A pending refresh alone is not revocation.
    pub(super) fn sync_owner_preference(&mut self) {
        let state = &self.guild_admin_tools;
        let Some((instance, change)) = &state.preference_draft else { return };
        let panel = self.server_settings.as_ref().filter(|p| {
            p.instance == *instance && p.active == change.tab() && p.guild_id == state.guild
        });
        let stale = panel.is_none_or(|p| {
            self.tools_online() && (
                !self.resolved_guild_access(&p.guild_id).owner ||
                state.data.as_ref().is_some_and(|tools| {
                    !tools.owner || state.saving_preference.is_none() && !change.changes(&tools.settings)
                })
            )
        });
        if stale {
            self.guild_admin_tools.preference_draft = None;
            self.guild_admin_tools.preference_error = None;
        }
    }

    fn owner_draft(&self, tab: &str) -> Option<&PreferenceChange> {
        let (instance, draft) = self.guild_admin_tools.preference_draft.as_ref()?;
        self.server_settings.as_ref().filter(|s| s.instance == *instance && s.active == tab)?;
        (draft.tab() == tab).then_some(draft)
    }

    pub(crate) fn ss_owner_dirty(&self, tab: &str) -> bool {
        let Some(change) = self.owner_draft(tab) else { return false };
        self.admin_owner().is_none_or(|tools| change.changes(&tools.settings))
    }

    pub(crate) fn ss_owner_saving(&self, tab: &str) -> bool {
        self.owner_draft(tab).is_some() && self.guild_admin_tools.saving_preference.is_some()
    }

    pub(crate) fn ss_owner_reset(&mut self, tab: &str, cx: &mut Context<Self>) {
        if self.owner_draft(tab).is_some() && !self.ss_owner_saving(tab) {
            self.guild_admin_tools.preference_draft = None;
            self.guild_admin_tools.preference_error = None;
            cx.notify();
        }
    }

    pub(crate) fn ss_owner_save(&mut self, tab: &str, cx: &mut Context<Self>) {
        self.sync_owner_preference();
        if let Some(change) = self.owner_draft(tab).cloned() {
            let instance = self.server_settings.as_ref().unwrap().instance;
            if !self.preference_scope(instance, tab) {
                self.guild_admin_tools.preference_error = Some((instance, change.tab()));
                cx.notify();
                return;
            }
            self.save_preference(instance, change, cx);
        }
    }

    fn edit_preference(&mut self, instance: u64, change: PreferenceChange, cx: &mut Context<Self>) {
        if !self.preference_scope(instance, change.tab()) || self.guild_admin_tools.saving_preference.is_some() {
            return;
        }
        let changed = self.admin_owner().is_some_and(|t| change.changes(&t.settings));
        self.guild_admin_tools.preference_draft = changed.then_some((instance, change));
        self.guild_admin_tools.preference_error = None;
        cx.notify();
    }

    fn preference_scope(&self, instance: u64, tab: &str) -> bool {
        self.tools_online()
            && self
                .server_settings
                .as_ref()
                .is_some_and(|s| s.instance == instance && s.active == tab)
            && self.admin_owner().is_some()
    }

    fn save_preference(&mut self, instance: u64, change: PreferenceChange, cx: &mut Context<Self>) {
        let tab = change.tab();
        let state = &self.guild_admin_tools;
        if state.saving_preference.is_some() || state.loading || !self.preference_scope(instance, tab) {
            return;
        }
        let Some(body) = self.admin_owner().and_then(|t| change.payload(&t.settings)) else {
            return;
        };
        let token = next_request_epoch();
        let snapshot = state.request;
        let guild = state.guild.clone();
        let community = if tab == "community" { self.ss_community_submission() } else { None };
        let path = format!("/api/v1/guilds/{guild}/tools");
        self.guild_admin_tools.saving_preference = Some(token);
        self.guild_admin_tools.preference_error = None;
        cx.notify();
        self.run_in_background(
            move |api| api.silent_json::<Preferences>(Method::PUT, &path, Some(&body)),
            move |this, result, cx| {
                let state = &mut this.guild_admin_tools;
                if state.guild != guild || state.saving_preference != Some(token) {
                    return;
                }
                state.saving_preference = None;
                let same_panel = this
                    .server_settings
                    .as_ref()
                    .is_some_and(|s| s.instance == instance && s.guild_id == guild);
                if let Some(saved) = result.ok().filter(|r| r.valid() && !change.changes(r)) {
                    if state.preference_draft.as_ref().is_some_and(|(i,d)| *i == instance && d == &change) {
                        state.preference_draft = None;
                    }
                    // A permission event may have invalidated the old /tools
                    // snapshot. Never restore an older owner or room list.
                    if state.request == snapshot {
                        if let Some(data) = state.data.as_mut().filter(|data| data.owner) {
                            data.settings = saved;
                        }
                    } else if !state.loading {
                        this.refresh_guild_admin_tools(cx);
                    }
                    if same_panel && tab == "invites" {
                        if let Some(i) = this.server_settings.as_mut().and_then(|s| s.invites.as_mut()) {
                            if matches!(i.widget_draft.take(), Some(WidgetDraft::Manual(_))) {
                                this.ss_invites_load(cx);
                            }
                        }
                    }
                    if same_panel {
                        if let Some(submission) = community {
                            this.ss_community_save(submission, cx);
                        }
                        this.toast(crate::auth::ToastKind::Success, tr("guildTools.saved"), "", cx);
                    }
                } else if same_panel {
                    state.preference_error = Some((instance, tab));
                    let key = if tab == "invites" {
                        "guildTools.configError"
                    } else {
                        "common.error"
                    };
                    this.toast(crate::auth::ToastKind::Error, tr(key), "", cx);
                    this.refresh_guild_admin_tools(cx);
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn owner_settings_section(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.server_settings.as_ref()?;
        let visible = self.tools_online() && self.resolved_guild_access(&panel.guild_id).owner;
        #[cfg(debug_assertions)]
        let visible = visible || self.role_fixture_open();
        if !visible { return None; }
        if self.guild_admin_tools.failure && self.guild_admin_tools.guild == panel.guild_id {
            return Some(
                row()
                    .child(note(tr("common.error")))
                    .child(button(
                        "owner-options-retry",
                        tr("common.retry"),
                        false,
                        HomeView::refresh_guild_admin_tools,
                        cx,
                    ))
                    .into_any_element(),
            );
        }
        let instance = panel.instance;
        let settings = &self.role_display_tools()?.settings;
        let busy = self.guild_admin_tools.saving_preference.is_some() || self.guild_admin_tools.loading;
        let section = match panel.active {
            "community" => {
                let current = match self.owner_draft("community") {
                    Some(JoinAssurance(level)) => *level,
                    _ => settings.join_assurance,
                };
                let mut select = Select::new(
                    "ss-join-assurance",
                    Some(SharedString::from(current.to_string())),
                )
                .full_width()
                .wrap_labels()
                .rtl(crate::i18n::rtl())
                .height(40.)
                .disabled(busy);
                for (level, (key, icon)) in [
                    ("guildTools.level0", "icons/solar-global-bold-duotone.svg"),
                    ("guildTools.level1", "icons/solar-letter-bold-duotone.svg"),
                    ("guildTools.level2", "icons/solar-clock-circle-bold-duotone.svg"),
                    ("guildTools.level3", "icons/solar-shield-keyhole-bold-duotone.svg"),
                ]
                .into_iter()
                .enumerate()
                {
                    select = select.option(level.to_string(), tr(key)).option_icon(icon);
                }
                let view = cx.entity();
                column()
                    .min_w_0()
                    .child(
                        SectionHeader::new(tr("guildTools.joinSecurity"))
                            .rtl(crate::i18n::rtl())
                            .icon("icons/solar-shield-check-bold-duotone.svg")
                            .description(tr("guildTools.assurance")),
                    )
                    .child(div().w_full().min_w_0().debug_selector(|| "ss-join-assurance".into())
                        .child(select.on_change(move |value, _, cx| {
                            if let Ok(level) = value.parse::<u8>() {
                                view.update(cx, |this, cx| this.edit_preference(instance, JoinAssurance(level), cx));
                            }
                        })))
            }
            "general" => {
                let current = match self.owner_draft("general") {
                    Some(OwnerInstallsOnly(value)) => *value,
                    _ => settings.owner_installs_only,
                };
                column()
                    .child(
                        SectionHeader::new(tr("guildTools.serverPermissions"))
                            .icon("icons/solar-shield-user-bold-duotone.svg"),
                    )
                    .child(
                        SwitchCard::new("ss-owner-installs", tr("guildTools.installs"), current)
                            .description(tr("guildTools.installsHint"))
                            .disabled(busy)
                            .on_toggle(cx.listener(move |this, _, _, cx| {
                                this.edit_preference(instance, OwnerInstallsOnly(!current), cx)
                            })),
                    )
            }
            "emojis" => {
                let current = settings.emoji_copy_enabled;
                column()
                    .child(
                        SectionHeader::new(tr("guildTools.emojiSharing"))
                            .icon("icons/solar-emoji-funny-circle-bold-duotone.svg"),
                    )
                    .child(
                        SwitchCard::new("ss-emoji-sharing", tr("guildTools.emojiOpt"), current)
                            .description(tr("guildTools.emojiSharingHint"))
                            .disabled(busy)
                            .on_toggle(cx.listener(move |this, _, _, cx| {
                                this.save_preference(instance, EmojiCopyEnabled(!current), cx)
                            })),
                    )
            }
            "invites" => self.invite_widget(instance, settings, busy, cx)?,
            _ => return None,
        };
        Some(section.when(panel.active != "invites" && self.guild_admin_tools.preference_error == Some((instance, panel.active)), |section| {
            section.child(note(tr("server.operationFailed")).text_color(Theme::status_error()))
        }).into_any_element())
    }

    fn invite_widget(
        &self,
        instance: u64,
        settings: &Preferences,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Div> {
        let panel = self.server_settings.as_ref()?;
        let invites = panel.invites.as_ref()?;
        let saved = settings.widget_invite.as_str();
        let rtl = crate::i18n::rtl();
        let manual = match &invites.widget_draft {
            Some(WidgetDraft::Manual(editor)) => Some(editor),
            _ => None,
        };
        let selected = match &invites.widget_draft {
            Some(WidgetDraft::Selected(code)) => code.as_str(),
            Some(WidgetDraft::Manual(_)) => MANUAL,
            None => saved,
        };
        let changed = invites.widget_draft.is_some();
        let failed = invites.widget_load_failed();
        let codes = invites.widget_codes();
        let loaded = codes.is_some();
        let mut select = Select::new("ss-widget-code", Some(SharedString::from(selected.to_owned())))
            .full_width()
            .rtl(rtl)
            .height(36.)
            .disabled(busy || !loaded)
            .placeholder(tr("guildTools.chooseInvite"))
            .option("", tr("guildTools.widgetOff"));
        let mut available = false;
        let mut empty = true;
        for code in codes.into_iter().flatten().filter(|c| valid_widget_code(c)) {
            empty = false;
            available |= code == selected;
            select = select.option(code.to_owned(), code.to_owned());
        }
        let missing = manual.is_none() && !selected.is_empty() && !available;
        if missing {
            select = select.option(selected.to_owned(), selected.to_owned()).option_disabled();
        }
        let view = cx.entity();
        let select = select
            .option(MANUAL, tr("guildTools.widgetManual"))
            .on_change(move |value, _, cx| {
                view.update(cx, |this, cx| this.edit_widget(instance, Some(value.as_ref()), cx));
            });
        let active = available && !changed;
        let hint = if failed {
            "serverSettings.invites.loadFailed"
        } else if !loaded {
            "common.loading"
        } else if manual.is_some() {
            "guildTools.widgetManualHint"
        } else if missing {
            "guildTools.widgetUnavailable"
        } else if available {
            "guildTools.widgetLinkHint"
        } else if changed {
            "guildTools.widgetDisableHint"
        } else if empty {
            "guildTools.widgetEmpty"
        } else {
            "guildTools.widgetSetup"
        };

        let label = row()
            .when(rtl, |r| r.flex_row_reverse())
            .child(icon("icons/solar-link-bold-duotone.svg", 16., Theme::text_tertiary()))
            .child(note(tr("guildTools.widgetLink")).text_size(px(14.))
                .font(crate::theme::inter(FontWeight::MEDIUM)))
            .when(active, |r| r.child(
                div().rounded(px(6.)).px(px(8.)).py(px(2.))
                    .bg(alpha(tw::emerald_500(), 0.1)).text_color(tw::emerald_500())
                    .text_size(px(11.)).font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .child(tr("serverSettings.invites.vanityActiveLabel")),
            ));
        let controls = row()
            .gap(px(12.)).px(px(16.)).py(px(12.))
            .when(rtl, |r| r.flex_row_reverse())
            .child(
                div().flex().flex_col().flex_grow().flex_shrink().flex_basis(px(240.)).min_w_0()
                    .gap(px(4.)).when(rtl, |d| d.text_right())
                    .child(label)
                    .child(note(tr(hint)).text_color(if failed || (loaded && missing) {
                        Theme::status_error()
                    } else {
                        Theme::text_tertiary()
                    })),
            )
            .map(|r| if failed {
                r.child(button("ss-widget-retry", tr("common.retry"), busy, HomeView::ss_invites_load, cx))
            } else {
                r.child(div().w(px(240.)).max_w_full().min_w_0().child(select))
            });
        let mut card = column().gap(px(0.)).min_w_0()
            .rounded(px(12.)).border_1().border_color(Theme::border_default())
            .bg(alpha(Theme::surface_raised(), 0.5))
            .child(controls);
        let panel_row = || div().min_w_0().border_t_1().border_color(Theme::border_default())
            .px(px(16.)).py(px(12.));
        if changed {
            let code = manual.map_or(selected, |editor| editor.read(cx).text().trim()).to_owned();
            let invalid = manual.is_some() && !valid_widget_code(&code);
            let disabled = busy || !loaded || missing || invalid || code == saved;
            let mut actions = panel_row().flex().flex_wrap().gap(px(8.)).items_center().justify_end()
                .when(rtl, |r| r.flex_row_reverse());
            if let Some(editor) = manual {
                actions = actions.child(
                    div().flex_grow().flex_shrink().flex_basis(px(176.)).min_w_0()
                        .child(Field::new("ss-widget-manual", editor).box_height(36.)),
                );
            }
            let error = if self.guild_admin_tools.preference_error == Some((instance, "invites")) {
                Some("guildTools.configError")
            } else if invalid && !code.is_empty() {
                Some("guildTools.widgetInvalid")
            } else {
                None
            };
            let save = Button::frame("ss-widget-save")
                .debug_selector(|| "ss-widget-save".into())
                .flex_none().h(px(36.)).px(px(16.)).rounded(px(8.))
                .bg(Theme::accent_primary()).text_color(Theme::on_accent_button())
                .text_size(px(14.)).font(crate::theme::inter(FontWeight::SEMIBOLD))
                .when(disabled, |b| b.opacity(0.5))
                .when(!disabled, |b| jubbio_ui::focus::tabbable(b).cursor_pointer()
                    .hover(|s| s.bg(Theme::accent_primary_hover()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.save_preference(instance, WidgetInvite(code.clone()), cx)
                    })))
                .child(tr("common.save"));
            card = card.child(actions
                .child(Button::new("ss-widget-cancel", tr("common.cancel"))
                    .variant(ButtonVariant::Ghost).flat().disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| this.edit_widget(instance, None, cx)))
                    .into_div().rounded(px(8.)).text_color(Theme::text_secondary()))
                .child(save));
            if let Some(key) = error {
                card = card.child(panel_row().text_color(Theme::status_error()).text_size(px(14.))
                    .when(rtl, |r| r.text_right()).child(tr(key)));
            }
        } else if active {
            let guild_id = panel.guild_id.as_str();
            #[cfg(debug_assertions)]
            let guild_id = if self.role_fixture_open() { "78012014" } else { guild_id };
            if let Some(code) = settings.embed(true, guild_id) {
                let saved_code = saved.to_owned();
                let copy = Button::new("ss-widget-copy", tr("guildTools.copyEmbed"))
                    .size(ButtonSize::Sm)
                    .variant(ButtonVariant::Ghost).flat()
                    .icon(crate::ui::action_icons::COPY)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, _, cx| this.copy_widget(instance, &saved_code, cx)))
                    .into_div().debug_selector(|| "ss-widget-copy".into())
                    .rounded(px(8.)).text_size(px(12.)).text_color(Theme::text_primary())
                    .bg(alpha(Theme::surface_inset(), 0.7));
                card = card.child(panel_row().flex().flex_col().gap(px(8.))
                    .child(row().justify_between().when(rtl, |r| r.flex_row_reverse())
                        .child(note(tr("guildTools.embed")).min_w_0().flex_grow().flex_basis(px(240.))
                            .text_size(px(14.)).font(crate::theme::inter(FontWeight::MEDIUM))
                            .when(rtl, |d| d.text_right()))
                        .child(copy))
                    .child(note(code).min_w_0().rounded(px(8.)).px(px(12.)).py(px(8.))
                        .font_family("Consolas").text_size(px(12.)).line_height(px(20.))
                        .text_color(Theme::text_tertiary()).bg(alpha(Theme::surface_base(), 0.7))));
            }
        }
        Some(column().min_w_0()
            .child(SectionHeader::new(tr("guildTools.widget"))
                .rtl(rtl)
                .icon("icons/solar-code-bold-duotone.svg")
                .description(tr("guildTools.widgetInfo")))
            .child(card))
    }

    fn edit_widget(&mut self, instance: u64, selection: Option<&str>, cx: &mut Context<Self>) {
        if !self.preference_scope(instance, "invites") || self.guild_admin_tools.saving_preference.is_some() {
            return;
        }
        let Some(tools) = self.admin_owner() else { return };
        let draft = match selection {
            Some(MANUAL) => {
                let editor = input("", tr("guildTools.code"), 10, cx);
                cx.subscribe(&editor, |_, _, _: &Edited, cx| cx.notify()).detach();
                Some(WidgetDraft::Manual(editor))
            }
            Some(code) if code != tools.settings.widget_invite => Some(WidgetDraft::Selected(code.to_owned())),
            _ => None,
        };
        if let Some(invites) = self.server_settings.as_mut().and_then(|s| s.invites.as_mut()) {
            invites.widget_draft = draft;
            self.guild_admin_tools.preference_error = None;
            cx.notify();
        }
    }

    fn copy_widget(&mut self, instance: u64, selected: &str, cx: &mut Context<Self>) {
        if !self.preference_scope(instance, "invites") || self.guild_admin_tools.saving_preference.is_some() {
            return;
        }
        let Some(i) = self.server_settings.as_ref().and_then(|s| s.invites.as_ref()) else {
            return;
        };
        if i.widget_draft.is_some()
            || !i
                .widget_codes()
                .is_some_and(|mut codes| codes.any(|code| code == selected))
        {
            return;
        }
        if let Some(code) = self
            .admin_owner()
            .filter(|t| t.settings.widget_invite == selected)
            .and_then(|t| t.settings.embed(t.owner, &self.guild_admin_tools.guild))
        {
            cx.write_to_clipboard(ClipboardItem::new_string(code));
            self.toast(crate::auth::ToastKind::Success, tr("common.copied"), "", cx);
        }
    }
}
