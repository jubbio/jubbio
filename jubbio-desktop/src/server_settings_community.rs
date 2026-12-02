//! Community settings tab of the server settings panel
//! (`components/app/server/settings/CommunitySettings.tsx`).
//!
//! The community-mode toggle; the rules channel status; the system (notification) channel picker
//! with its welcome / leave / boost message-type switches; and the boost-announcement channel
//! picker. Backed by the guild general-settings REST (`is_community`, `system_channel_id`,
//! `system_channel_flags`, `boost_channel_id`). Channels come from the socket-first channel store.
//!
//! Note: `system_channel_flags` bits are INVERTED like the web — a set bit DISABLES that message
//! type (bit 1 welcome, 2 boost, 4 leave), so the switches show `(flags & bit) == 0` as "on".
//!
use crate::home::HomeView;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, SharedString, Window};
use std::collections::HashMap;

const FLAG_WELCOME: i64 = 1;
const FLAG_BOOST: i64 = 2;
const FLAG_LEAVE: i64 = 4;

/// A text channel option for the pickers.
#[derive(Clone)]
pub struct ChannelOpt {
    pub id: String,
    pub name: String,
}

/// Community tab state.
pub struct CommunityState {
    pub loaded: bool,
    pub error: Option<String>,
    pub text_channels: Vec<ChannelOpt>,
    pub rules_channel: Option<String>,
    pub is_community: bool,
    pub system_channel_id: Option<String>,
    pub system_flags: i64,
    pub boost_channel_id: Option<String>,
    // baselines
    pub base_is_community: bool,
    pub base_system_channel_id: Option<String>,
    pub base_system_flags: i64,
    pub base_boost_channel_id: Option<String>,
    pub saving: bool,
}

impl CommunityState {
    fn dirty(&self) -> bool {
        self.is_community != self.base_is_community
            || self.system_channel_id != self.base_system_channel_id
            || self.system_flags != self.base_system_flags
            || self.boost_channel_id != self.base_boost_channel_id
    }
}

impl HomeView {
    pub(crate) fn ss_community_ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self
            .server_settings
            .as_ref()
            .and_then(|s| s.community.as_ref())
            .is_some()
        {
            return;
        }
        let guild_id = self
            .server_settings
            .as_ref()
            .map(|s| s.guild_id.clone())
            .unwrap_or_default();
        // Seed channel options from the socket-first store if available.
        let (text_channels, rules_channel) = self.ss_community_channels(&guild_id);
        if let Some(ss) = self.server_settings.as_mut() {
            ss.community = Some(CommunityState {
                loaded: false,
                error: None,
                text_channels,
                rules_channel,
                is_community: false,
                system_channel_id: None,
                system_flags: 0,
                boost_channel_id: None,
                base_is_community: false,
                base_system_channel_id: None,
                base_system_flags: 0,
                base_boost_channel_id: None,
                saving: false,
            });
        }
        self.ss_load_community(guild_id, cx);
    }

    /// Reads the guild's text channels and the rules channel from the channel store.
    fn ss_community_channels(&self, guild_id: &str) -> (Vec<ChannelOpt>, Option<String>) {
        let Some(cats) = self.known_channels(guild_id) else {
            return (Vec::new(), None);
        };
        let mut text = Vec::new();
        let mut rules = None;
        for cat in &cats {
            for ch in &cat.channels {
                match ch.channel_type.as_str() {
                    "text" | "announcement" | "" => text.push(ChannelOpt {
                        id: ch.id.clone(),
                        name: ch.name.clone(),
                    }),
                    "rules" => rules = Some(ch.name.clone()),
                    _ => {}
                }
            }
        }
        (text, rules)
    }

    fn ss_load_community(&mut self, guild_id: String, cx: &mut Context<Self>) {
        let Some(instance) = self.server_settings.as_ref().map(|s| s.instance) else {
            return;
        };
        let target = guild_id.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::get_guild_general_settings(&api, &target),
            move |this, result, cx| {
                let Some(cs) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild_id && s.instance == instance)
                    .and_then(|s| s.community.as_mut())
                else {
                    return;
                };
                cs.loaded = true;
                match result {
                    Ok(settings) => {
                        cs.is_community = settings.is_community.unwrap_or(false);
                        cs.system_channel_id = settings.system_channel_id;
                        cs.system_flags = settings.system_channel_flags.unwrap_or(0);
                        cs.boost_channel_id = settings.boost_channel_id;
                        cs.base_is_community = cs.is_community;
                        cs.base_system_channel_id = cs.system_channel_id.clone();
                        cs.base_system_flags = cs.system_flags;
                        cs.base_boost_channel_id = cs.boost_channel_id.clone();
                        cs.error = None;
                    }
                    Err(error) => cs.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn ss_community_save(&mut self, cx: &mut Context<Self>) {
        let Some(cs) = self.server_settings.as_ref().and_then(|s| s.community.as_ref()) else {
            return;
        };
        if cs.saving || !cs.dirty() {
            return;
        }
        let guild_id = self
            .server_settings
            .as_ref()
            .map(|s| s.guild_id.clone())
            .unwrap_or_default();
        if !self
            .resolved_guild_access(&guild_id)
            .has(crate::permissions::MANAGE_GUILD)
        {
            return;
        }
        let instance = self.server_settings.as_ref().unwrap().instance;
        let mut payload: HashMap<String, serde_json::Value> = HashMap::new();
        if cs.is_community != cs.base_is_community {
            payload.insert("is_community".into(), serde_json::Value::Bool(cs.is_community));
        }
        if cs.system_channel_id != cs.base_system_channel_id {
            payload.insert(
                "system_channel_id".into(),
                cs.system_channel_id
                    .clone()
                    .map(serde_json::Value::String)
                    .unwrap_or(serde_json::Value::Null),
            );
        }
        if cs.boost_channel_id != cs.base_boost_channel_id {
            payload.insert(
                "boost_channel_id".into(),
                cs.boost_channel_id
                    .clone()
                    .map(serde_json::Value::String)
                    .unwrap_or(serde_json::Value::Null),
            );
        }
        if cs.system_flags != cs.base_system_flags {
            payload.insert(
                "system_channel_flags".into(),
                serde_json::Value::Number(cs.system_flags.into()),
            );
        }
        let (is_community, sys_id, sys_flags, boost_id) = (
            cs.is_community,
            cs.system_channel_id.clone(),
            cs.system_flags,
            cs.boost_channel_id.clone(),
        );

        if let Some(cs) = self.server_settings.as_mut().and_then(|s| s.community.as_mut()) {
            cs.saving = true;
        }
        cx.notify();
        let target = guild_id.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::update_general_settings_json(&api, &target, &payload),
            move |this, result, cx| {
                let Some(state) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild_id && s.instance == instance)
                else {
                    return;
                };
                let Some(cs) = state.community.as_mut() else { return };
                cs.saving = false;
                match result {
                    Ok(_) => {
                        cs.base_is_community = is_community;
                        cs.base_system_channel_id = sys_id;
                        cs.base_system_flags = sys_flags;
                        cs.base_boost_channel_id = boost_id;
                        cs.error = None;
                    }
                    Err(error) => {
                        cs.error = Some(error.message.clone());
                        this.toast(crate::auth::ToastKind::Error, &error.message, "", cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn ss_community_reset(&mut self, cx: &mut Context<Self>) {
        if let Some(cs) = self.server_settings.as_mut().and_then(|s| s.community.as_mut()) {
            cs.is_community = cs.base_is_community;
            cs.system_channel_id = cs.base_system_channel_id.clone();
            cs.system_flags = cs.base_system_flags;
            cs.boost_channel_id = cs.base_boost_channel_id.clone();
            cx.notify();
        }
    }

    /// True while the Community tab has unsaved edits (feeds the panel's save bar).
    pub(crate) fn ss_community_dirty(&self) -> bool {
        self.server_settings
            .as_ref()
            .and_then(|s| s.community.as_ref())
            .map(|c| c.loaded && c.dirty())
            .unwrap_or(false)
    }

    pub(crate) fn ss_community_saving(&self) -> bool {
        self.server_settings
            .as_ref()
            .and_then(|s| s.community.as_ref())
            .map(|c| c.saving)
            .unwrap_or(false)
    }

    // -----------------------------------------------------------------------
    // Rendering.
    // -----------------------------------------------------------------------

    pub(crate) fn ss_community(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ss_community_ensure_loaded(cx);
        if let Some(guild) = self.server_settings.as_ref().map(|s| s.guild_id.clone()) {
            let (channels, rules) = self.ss_community_channels(&guild);
            if let Some(cs) = self.server_settings.as_mut().and_then(|s| s.community.as_mut()) {
                cs.text_channels = channels;
                cs.rules_channel = rules;
            }
        }
        let cs = self
            .server_settings
            .as_ref()
            .and_then(|s| s.community.as_ref())
            .expect("community");
        if !cs.loaded {
            return div()
                .py(px(64.0))
                .flex()
                .items_center()
                .justify_center()
                .child(crate::ui::spinner("ss-comm-load", 32.0, Theme::accent_primary()))
                .into_any_element();
        }
        if let Some(error) = cs.error.as_ref().filter(|_| !cs.dirty()) {
            return div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(error.clone())
                .child(
                    crate::ui::Button::new("ss-community-retry", crate::i18n::tr("common.retry")).on_click(
                        cx.listener(|this, _, _, cx| {
                            if let Some(state) = this.server_settings.as_mut() {
                                state.community = None;
                            }
                            this.ss_community_ensure_loaded(cx);
                        }),
                    ),
                )
                .into_any_element();
        }
        let is_community = cs.is_community;
        let rules_channel = cs.rules_channel.clone();
        let system_channel_id = cs.system_channel_id.clone();
        let boost_channel_id = cs.boost_channel_id.clone();
        let system_flags = cs.system_flags;
        let tr = crate::i18n::tr;
        let head = |icon_path: &'static str, title: &str, description: &str, mb: f32| {
            crate::ui::SectionHeader::new(title).icon(icon_path).description(description).mb(mb).element()
        };

        // Topluluk modu: `VisibilitySwitch variant="community"`
        let mode = div()
            .flex()
            .flex_col()
            .child(head(
                "icons/solar-global-bold-duotone.svg",
                tr("serverSettings.general.communityMode"),
                tr("serverSettings.general.communityModeDesc"),
                8.0,
            ))
            .child(
                crate::ui::VisibilitySwitch::new(
                    "ss-comm-is_community",
                    is_community,
                    tr("serverSettings.general.communityToggle"),
                    tr("serverSettings.general.communityOn"),
                    tr("serverSettings.general.communityOff"),
                )
                .variant(crate::ui::VisibilityVariant::Community)
                .on_change(cx.listener(|this, value: &bool, _, cx| {
                    if let Some(cs) = this.server_settings.as_mut().and_then(|s| s.community.as_mut()).filter(|c| !c.saving) {
                        cs.is_community = *value;
                        cx.notify();
                    }
                })),
            );

        // Kurallar kanalı: the active card, or the dashed "create" button
        let dark = Theme::is_dark();
        let rules_body = match rules_channel {
            Some(name) => div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .rounded(px(12.0))
                .px(px(16.0))
                .py(px(12.0))
                .border_1()
                .border_color(if dark { alpha(tw::teal_800(), 0.25) } else { alpha(tw::teal_600(), 0.15) })
                .bg(if dark { alpha(tw::teal_950(), 0.3) } else { alpha(tw::teal_500(), 0.05) })
                .child(
                    div()
                        .size(px(32.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .bg(gpui::linear_gradient(
                            135.0,
                            gpui::linear_color_stop(tw::amber_500(), 0.0),
                            gpui::linear_color_stop(tw::amber_600(), 1.0),
                        ))
                        .child(icon("icons/solar-hashtag-bold-duotone.svg", 16.0, Theme::text_primary())),
                )
                .child(
                    div()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .child(SharedString::from(format!("# {name}"))),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(if dark { alpha(tw::teal_400(), 0.8) } else { tw::teal_700() })
                                .child(tr("serverSettings.community.rulesChannelActive")),
                        ),
                )
                .into_any_element(),
            None => crate::ui::Button::frame("ss-create-rules")
                .w_full()
                .gap(px(12.0))
                .px(px(16.0))
                .py(px(12.0))
                .rounded(px(12.0))
                .border_1()
                .border_dashed()
                .border_color(Theme::border_strong())
                .bg(alpha(Theme::surface_overlay(), 0.4))
                .cursor_pointer()
                .hover(|style| style.border_color(alpha(Theme::accent_primary(), 0.3)).bg(Theme::accent_subtle()))
                .on_click(cx.listener(|this, _, window, cx| this.ss_open_rules_channel(window, cx)))
                .child(
                    div()
                        .size(px(32.0))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(8.0))
                        .bg(alpha(Theme::surface_inset(), 0.6))
                        .child(icon("icons/lucide-plus.svg", 16.0, Theme::text_tertiary())),
                )
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .line_height(px(20.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .child(tr("serverSettings.community.createRulesChannel")),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(Theme::text_muted())
                                .child(tr("serverSettings.community.createRulesChannelDesc")),
                        ),
                )
                .into_any_element(),
        };
        let rules = div()
            .flex()
            .flex_col()
            .child(head(
                "icons/solar-document-text-bold-duotone.svg",
                tr("serverSettings.community.rulesChannel"),
                tr("serverSettings.community.rulesChannelDesc"),
                8.0,
            ))
            .child(rules_body);

        // Bildirim kanalları: the system channel and, once one is chosen, the message types
        let mut system = div()
            .flex()
            .flex_col()
            .child(head(
                "icons/solar-bell-bing-bold-duotone.svg",
                tr("serverSettings.community.systemChannel"),
                tr("serverSettings.community.systemChannelDesc"),
                12.0,
            ))
            .child(self.ss_channel_picker("system", system_channel_id.clone(), tr("serverSettings.community.selectSystemChannel"), cx));
        if system_channel_id.is_some() {
            let boost_open = system_flags & FLAG_BOOST == 0;
            let boost_picker = boost_open.then(|| {
                div().px(px(16.0)).pb(px(14.0)).pt(px(4.0)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .rounded(px(8.0))
                        .px(px(8.0))
                        .py(px(10.0))
                        .border_1()
                        .border_color(alpha(tw::rose_500(), 0.1))
                        .bg(alpha(tw::rose_500(), 0.04))
                        .child(
                            div()
                                .size(px(24.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.0))
                                .bg(alpha(tw::rose_500(), 0.1))
                                .child(icon("icons/solar-arrow-right-bold.svg", 12.0, alpha(tw::rose_400(), 0.8))),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(self.ss_channel_picker("boost", boost_channel_id.clone(), "", cx)),
                        ),
                )
            });
            system = system.child(
                div()
                    .mt(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_tertiary())
                            .child(SharedString::from(tr("serverSettings.community.systemMessageTypes").to_uppercase())),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(self.ss_flag_card(
                                "welcome",
                                FLAG_WELCOME,
                                "icons/solar-hand-shake-bold-duotone.svg",
                                (tw::green_400(), tw::green_500()),
                                tr("serverSettings.community.flagWelcome"),
                                tr("serverSettings.community.flagWelcomeDesc"),
                                system_flags,
                                None,
                                cx,
                            ))
                            .child(self.ss_flag_card(
                                "leave",
                                FLAG_LEAVE,
                                "icons/solar-logout-2-bold-duotone.svg",
                                (tw::orange_400(), tw::orange_500()),
                                tr("serverSettings.community.flagLeave"),
                                tr("serverSettings.community.flagLeaveDesc"),
                                system_flags,
                                None,
                                cx,
                            ))
                            .child(self.ss_flag_card(
                                "boost",
                                FLAG_BOOST,
                                "icons/solar-gas-station-bold-duotone.svg",
                                (tw::rose_400(), tw::rose_500()),
                                tr("serverSettings.community.flagBoost"),
                                tr("serverSettings.community.flagBoostDesc"),
                                system_flags,
                                boost_picker.map(|picker| picker.into_any_element()),
                                cx,
                            )),
                    ),
            );
        }

        // `space-y-8`
        div()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .child(mode)
            .child(crate::server_settings::separator())
            .child(rules)
            .child(crate::server_settings::separator())
            .child(system)
            .into_any_element()
    }

    /// A message-type card: the row (tinted icon tile, title, description, switch) and, for the boost card, the
    /// channel picker under it. `flags & bit == 0` means ENABLED (the bits are inverted like the web's).
    #[allow(clippy::too_many_arguments)]
    fn ss_flag_card(
        &self,
        id: &'static str,
        bit: i64,
        icon_path: &'static str,
        (ink, tile): (gpui::Rgba, gpui::Rgba),
        title: &str,
        desc: &str,
        flags: i64,
        extra: Option<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let enabled = flags & bit == 0;
        let toggle = move |this: &mut HomeView, cx: &mut Context<HomeView>| {
            if let Some(cs) = this.server_settings.as_mut().and_then(|s| s.community.as_mut()).filter(|c| !c.saving) {
                cs.system_flags ^= bit;
                cx.notify();
            }
        };
        let has_extra = extra.is_some();
        let row = crate::ui::Button::frame(SharedString::from(format!("ss-flag-card-{id}")))
            .w_full()
            .justify_between()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .when(has_extra, |row| row.rounded_t(px(11.0)))
            .when(!has_extra, |row| row.rounded(px(11.0)))
            .cursor_pointer()
            .hover(|style| style.bg(alpha(Theme::surface_overlay(), 0.3)))
            .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .size(px(32.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.0))
                            .bg(alpha(tile, 0.1))
                            .child(icon(icon_path, 16.0, ink)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(title.to_owned())),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(desc.to_owned())),
                            ),
                    ),
            )
            .child(
                crate::ui::Switch::new(SharedString::from(format!("ss-flag-{id}")), enabled).on_toggle(cx.listener(
                    move |this, _, _, cx| {
                        cx.stop_propagation();
                        toggle(this, cx);
                    },
                )),
            );
        div()
            .w_full()
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_overlay(), 0.2))
            .overflow_hidden()
            .child(row)
            .children(extra)
            .into_any_element()
    }

    /// The channel picker (the web `<Select>` over the text channels): the "none" option first, a `#` icon on each
    /// channel. The boost picker is the borderless one beside the arrow tile and leaves out the system channel.
    fn ss_channel_picker(&self, key: &'static str, selected: Option<String>, placeholder: &str, cx: &mut Context<Self>) -> AnyElement {
        let cs = self.server_settings.as_ref().and_then(|s| s.community.as_ref()).expect("community");
        let boost = key == "boost";
        let view = cx.entity();
        let tr = crate::i18n::tr;
        let mut select = crate::ui::Select::new(
            SharedString::from(format!("ss-pick-{key}")),
            Some(SharedString::from(selected.unwrap_or_else(|| "none".into()))),
        )
        .full_width()
        .placeholder(placeholder.to_owned());
        select = if boost {
            select
                .height(28.0)
                .bare(alpha(tw::rose_500(), 0.06), alpha(tw::rose_400(), 0.6))
                .option("none", tr("serverSettings.community.boostChannelDefault"))
                .option_icon("icons/solar-hashtag-bold-duotone.svg")
        } else {
            select
                .height(40.0)
                .surface(alpha(Theme::surface_overlay(), 0.4), Theme::border_default())
                .option("none", tr("serverSettings.community.noSystemChannel"))
        };
        for channel in &cs.text_channels {
            if boost && Some(&channel.id) == cs.system_channel_id.as_ref() {
                continue;
            }
            select = select.option(channel.id.clone(), channel.name.clone()).option_icon("icons/solar-hashtag-bold-duotone.svg");
        }
        select
            .on_change(move |value, _, cx| {
                let picked = (value.as_ref() != "none").then(|| value.to_string());
                view.update(cx, |this, cx| {
                    if let Some(cs) = this.server_settings.as_mut().and_then(|s| s.community.as_mut()).filter(|c| !c.saving) {
                        match key {
                            "system" => cs.system_channel_id = picked,
                            "boost" => cs.boost_channel_id = picked,
                            _ => {}
                        }
                        cx.notify();
                    }
                });
            })
            .into_any_element()
    }
}
