//! Creator stream settings tab
//! (`components/app/server/settings/CreatorStreamSettings.tsx`).
//!
//! Lets a creator server pick its streaming platform (Twitch / Kick; YouTube shown disabled like the
//! web) and channel name, shows the current live status, and saves via `update_creator_settings`.
//!
//! OAuth opens in the system browser, with scoped polling of connected accounts in the native UI.
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::creators::UpdateCreatorSettingsData;
use crate::theme::{alpha, tw, Theme};
use crate::ui::icon;
use crate::ui::{Button, ButtonVariant, Field};
use std::collections::HashMap;
mod connections;
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, Rgba, SharedString, Window};

/// (value, label, colour, disabled) — React `PLATFORMS`.
const PLATFORMS: &[(&str, &str, u32, bool)] = &[
    ("twitch", "Twitch", 0x9146FF, false),
    ("kick", "Kick", 0x53FC18, false),
    ("youtube", "YouTube", 0xFF0000, true),
];

pub struct CreatorState {
    pub error: Option<String>,
    pub load_failed: bool,
    pub request: u64,
    pub channels: HashMap<String, String>,
    pub connections: Vec<crate::rest::connections::UserConnection>,
    pub connecting: Option<String>,
    pub poll_request: u64,
    pub loaded: bool,
    pub platform: String,
    pub channel: Entity<TextInput>,
    pub is_live: bool,
    pub stream_title: Option<String>,
    pub base_platform: String,
    pub base_channel: String,
    pub busy: bool,
}

impl CreatorState {
    fn dirty(&self, cx: &Context<HomeView>) -> bool {
        self.platform != self.base_platform || self.channel.read(cx).text() != self.base_channel
    }
}

impl HomeView {
    pub(crate) fn ss_creator_ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.server_settings.as_ref().and_then(|s| s.creator.as_ref()).is_some() {
            return;
        }
        let channel = cx.new(|cx| {
            TextInput::new(
                crate::i18n::tr("creatorPanel.channelPlaceholder"),
                false,
                cx,
            )
            .with_placeholder_alpha(1.0)
        });
        cx.subscribe(&channel, |this, _, _: &Edited, cx| {
            if let Some(c) = this.server_settings.as_mut().and_then(|s| s.creator.as_mut()) {
                c.channels
                    .insert(c.platform.clone(), c.channel.read(cx).text().to_owned());
                cx.notify();
            }
        })
        .detach();
        if let Some(ss) = self.server_settings.as_mut() {
            ss.creator = Some(CreatorState {
                error: None,
                load_failed: false,
                request: 0,
                channels: HashMap::new(),
                connections: Vec::new(),
                connecting: None,
                poll_request: 0,
                loaded: false,
                platform: "twitch".into(),
                channel,
                is_live: false,
                stream_title: None,
                base_platform: "twitch".into(),
                base_channel: String::new(),
                busy: false,
            });
        }
        let guild_id = self
            .server_settings
            .as_ref()
            .map(|s| s.guild_id.clone())
            .unwrap_or_default();
        self.ss_load_creator(guild_id, cx);
    }

    fn ss_creator_allowed(&self) -> bool {
        self.server_settings.as_ref().is_some_and(|s| {
            let a = self.resolved_guild_access(&s.guild_id);
            a.owner || a.owner_bypass
        })
    }

    fn ss_load_creator(&mut self, guild: String, cx: &mut Context<Self>) {
        if !self.ss_creator_allowed() {
            return;
        }
        let Some(s) = self.server_settings.as_mut() else { return };
        let instance = s.instance;
        let Some(c) = s.creator.as_mut() else { return };
        c.loaded = false;
        c.load_failed = false;
        c.error = None;
        c.request = crate::navigation::next_request_epoch();
        let request = c.request;
        let target = guild.clone();
        self.run_in_background(
            move |api| {
                let settings = crate::rest::creators::get_creator_settings(&api, &target)?;
                let connections = crate::rest::connections::get_user_connections(&api).unwrap_or_default();
                Ok((settings, connections))
            },
            move |this, result, cx| {
                let Some(c) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.creator.as_mut())
                    .filter(|c| c.request == request)
                else {
                    return;
                };
                c.loaded = true;
                match result {
                    Ok((data, connections)) => {
                        c.platform = data.stream_platform.unwrap_or_else(|| "twitch".into());
                        c.base_platform = c.platform.clone();
                        c.base_channel = data.stream_channel.unwrap_or_default();
                        c.is_live = data.is_live;
                        c.stream_title = data.stream_title;
                        c.connections = connections;
                        let current = c
                            .connections
                            .iter()
                            .find(|v| v.r#type == c.platform)
                            .map(|v| v.provider_username.clone())
                            .filter(|v| !v.is_empty())
                            .unwrap_or_else(|| c.base_channel.clone());
                        c.channels.insert(c.platform.clone(), current.clone());
                        c.channel.update(cx, |input, cx| input.set_text(&current, cx));
                    }
                    Err(error) => {
                        c.load_failed = true;
                        c.error = Some(error.message);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn ss_creator_save(&mut self, cx: &mut Context<Self>) {
        if !self.ss_creator_allowed() {
            return;
        }
        let Some(s) = self.server_settings.as_ref() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        let Some(c) = s
            .creator
            .as_ref()
            .filter(|c| c.loaded && !c.busy && c.connecting.is_none() && c.dirty(cx))
        else {
            return;
        };
        let platform = c.platform.clone();
        let channel = c.channel.read(cx).text().trim().to_owned();
        let connectable = matches!(platform.as_str(), "twitch" | "kick");
        if connectable && !c.connections.iter().any(|v| v.r#type == platform) {
            self.toast(
                crate::auth::ToastKind::Error,
                crate::i18n::tr("creatorPanel.mustConnect"),
                "",
                cx,
            );
            return;
        }
        if channel.is_empty() {
            self.toast(
                crate::auth::ToastKind::Error,
                crate::i18n::tr("creatorPanel.fillRequired"),
                "",
                cx,
            );
            return;
        }
        let c = self.server_settings.as_mut().unwrap().creator.as_mut().unwrap();
        c.busy = true;
        c.error = None;
        let payload = UpdateCreatorSettingsData {
            stream_platform: Some(platform.clone()),
            stream_channel: Some(channel.clone()),
            ..Default::default()
        };
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::creators::update_creator_settings(&api, &target, &payload),
            move |this, result, cx| {
                if result.is_ok() {
                    this.invalidate_stream_settings();
                    cx.notify();
                }
                let Some(c) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.creator.as_mut())
                else {
                    return;
                };
                c.busy = false;
                match result {
                    Ok(_) => {
                        c.base_platform = platform;
                        c.base_channel = channel;
                        this.toast(
                            crate::auth::ToastKind::Success,
                            crate::i18n::tr("creatorPanel.saved"),
                            "",
                            cx,
                        );
                    }
                    Err(error) => c.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn ss_creator_reset(&mut self, cx: &mut Context<Self>) {
        if let Some(cs) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.creator.as_mut())
            .filter(|c| !c.busy)
        {
            cs.platform = cs.base_platform.clone();
            let base = cs.base_channel.clone();
            let channel = cs.channel.clone();
            channel.update(cx, |input, cx| input.set_text(&base, cx));
            cx.notify();
        }
    }

    pub(crate) fn ss_creator_dirty(&self, cx: &Context<Self>) -> bool {
        self.server_settings
            .as_ref()
            .and_then(|s| s.creator.as_ref())
            .map(|c| c.loaded && c.dirty(cx))
            .unwrap_or(false)
    }
    pub(crate) fn ss_creator_saving(&self) -> bool {
        self.server_settings
            .as_ref()
            .and_then(|s| s.creator.as_ref())
            .map(|c| c.busy)
            .unwrap_or(false)
    }

    pub(crate) fn ss_creator(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.ss_creator_ensure_loaded(cx);
        let cs = self
            .server_settings
            .as_ref()
            .and_then(|s| s.creator.as_ref())
            .expect("creator");
        if !cs.loaded {
            return div()
                .py(px(48.0))
                .flex()
                .justify_center()
                .child(crate::ui::spinner("ss-creator-load", 28.0, Theme::text_muted()))
                .into_any_element();
        }
        if let Some(error) = cs.error.as_ref().filter(|_| cs.load_failed) {
            return div()
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(error.clone())
                .child(
                    Button::new("ss-creator-retry", crate::i18n::tr("common.retry")).on_click(cx.listener(
                        |this, _, _, cx| {
                            if let Some(guild) = this.server_settings.as_ref().map(|s| s.guild_id.clone()) {
                                this.ss_load_creator(guild, cx);
                            }
                        },
                    )),
                )
                .into_any_element();
        }
        let platform = cs.platform.clone();
        let error = cs.error.clone();
        let is_live = cs.is_live;
        let stream_title = cs.stream_title.clone();

        let tr = crate::i18n::tr;
        // `PLATFORMS` tabs: a segmented control, the chosen one raised.
        let mut plat_row = div().flex().gap(px(6.0)).p(px(4.0)).rounded(px(8.0)).bg(alpha(Theme::surface_inset(), 0.3)).border_1().border_color(alpha(Theme::border_subtle(), 0.5));
        for (id, label, color, disabled) in PLATFORMS {
            let active = platform == *id;
            let id = *id;
            let disabled = *disabled;
            let c: Rgba = gpui::rgb(*color);
            plat_row = plat_row.child(
                div()
                    .id(SharedString::from(format!("ss-creator-plat-{id}")))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(6.0))
                    .text_size(px(13.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .when(disabled, |d| d.opacity(0.3))
                    .when(active && !disabled, |d| d.bg(Theme::surface_raised()).text_color(Theme::text_primary()))
                    .when(!active || disabled, |d| d.text_color(Theme::text_muted()))
                    .when(!disabled, |d| d.cursor_pointer().when(!active, |d| d.hover(|s| s.text_color(Theme::text_secondary()))))
                    .when(!disabled, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(cs) = this.server_settings.as_mut().and_then(|s| s.creator.as_mut()) {
                                if cs.busy {
                                    return;
                                }
                                let previous = cs.channel.read(cx).text().to_owned();
                                cs.channels.insert(cs.platform.clone(), previous);
                                cs.platform = id.to_owned();
                                let value = cs
                                    .connections
                                    .iter()
                                    .find(|v| v.r#type == id)
                                    .map(|v| v.provider_username.clone())
                                    .filter(|v| !v.is_empty())
                                    .or_else(|| cs.channels.get(id).cloned())
                                    .unwrap_or_default();
                                cs.channel.update(cx, |input, cx| input.set_text(&value, cx));
                                cx.notify();
                            }
                        }))
                    })
                    .child(div().size(px(10.0)).rounded_full().bg(if active && !disabled { c } else { alpha(c, 0.55) }))
                    .child(SharedString::from(label.to_owned()))
                    .when(disabled, |d| d.child(div().text_size(px(9.0)).text_color(Theme::text_muted()).child(tr("nexus.comingSoon")))),
            );
        }

        let embed = {
            let channel = self.server_settings.as_ref().and_then(|s| s.creator.as_ref()).map(|c| c.channel.read(cx).text().trim().to_owned()).unwrap_or_default();
            (!channel.is_empty()).then(|| embed_url(&platform, &channel)).flatten()
        };
        let section_header = |icon_path: &'static str, title: SharedString, description: SharedString| {
            div()
                .mb(px(20.0))
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(crate::ui::icon(icon_path, 16.0, Theme::text_tertiary()))
                        .child(div().text_size(px(16.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::text_secondary()).child(title)),
                )
                .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(description))
        };

        // The live status: only while the platform says the stream is on (React: `isLive`).
        let live = is_live.then(|| {
            div()
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_overlay(), 0.4))
                .overflow_hidden()
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .bg(alpha(tw::red_500(), 0.15))
                                .child(crate::ui::icon("icons/solar-clapperboard-play-bold-duotone.svg", 16.0, tw::red_400())),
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
                                                .truncate()
                                                .text_size(px(15.0))
                                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                                .text_color(Theme::text_primary())
                                                .child(SharedString::from(stream_title.clone().filter(|t| !t.is_empty()).unwrap_or_else(|| tr("creatorPanel.liveNow").to_owned()))),
                                        )
                                        .child(
                                            div()
                                                .flex_none()
                                                .flex()
                                                .items_center()
                                                .gap(px(4.0))
                                                .px(px(6.0))
                                                .py(px(2.0))
                                                .rounded(px(4.0))
                                                .bg(alpha(tw::red_500(), 0.15))
                                                .border_1()
                                                .border_color(alpha(tw::red_500(), 0.2))
                                                .child(div().size(px(6.0)).rounded_full().bg(tw::red_500()))
                                                .child(div().text_size(px(9.0)).font(crate::theme::inter(FontWeight::BOLD)).text_color(tw::red_400()).child(tr("creatorPanel.liveBadge"))),
                                        ),
                                )
                                .child(div().mt(px(2.0)).text_size(px(13.0)).text_color(Theme::text_muted()).child(tr("creatorPanel.autoDetected"))),
                        ),
                )
        });

        // The preview: the stream itself while it is live (a native player placed over the box), else what to expect.
        let stream_source = if is_live { crate::stream_embed::StreamEmbed::source(&platform, &self.server_settings.as_ref().and_then(|s| s.creator.as_ref()).map(|c| c.channel.read(cx).text().trim().to_owned()).unwrap_or_default(), false, "creator-preview") } else { None };
        let clip = self.server_settings.as_ref().map(|s| s.content_scroll.clone());
        if stream_source.is_none() {
            crate::video::hide_stream();
        }
        let preview = embed.map(|url| {
            let url_text = url.clone();
            let area: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>> = std::rc::Rc::new(std::cell::Cell::new(None));
            let measure = area.clone();
            div()
                .flex()
                .flex_col()
                .child(section_header(
                    "icons/solar-monitor-bold-duotone.svg",
                    tr("creatorPanel.preview").into(),
                    tr("creatorPanel.previewDesc").into(),
                ))
                .child(
                    div()
                        .id("ss-creator-preview")
                        .w_full()
                        .h(px(220.0))
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(gpui::rgba(0x000000cc))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .p(px(24.0))
                        .relative()
                        .overflow_hidden()
                        .child(gpui::canvas(move |bounds, _, _| measure.set(Some(bounds)), |_, _, _, _| {}).absolute().inset_0())
                        .children(stream_source.map(|source| {
                            let clip = clip.clone();
                            gpui::canvas(
                                |_, _, _| {},
                                move |_, _, window, cx| {
                                    if let (Some(bounds), Some(clip)) = (area.get(), clip.as_ref()) {
                                        crate::video::place_stream(window, cx, &source, bounds, clip.bounds(), None);
                                    }
                                },
                            )
                            .absolute()
                            .inset_0()
                        }))
                        .child(crate::ui::icon("icons/solar-tv-bold-duotone.svg", 40.0, gpui::rgba(0xffffff1a)))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(gpui::rgba(0xffffff4d))
                                .text_center()
                                .child(if is_live { tr("creatorPanel.liveNow") } else { tr("creatorPanel.previewOffline") }),
                        )
                        .child(div().max_w_full().truncate().px(px(16.0)).text_size(px(10.0)).text_color(gpui::rgba(0xffffff26)).font_family("Consolas").child(SharedString::from(url_text)))
                        .when(is_live, |d| {
                            d.cursor_pointer().on_click(move |_, _, cx| cx.open_url(&url))
                        }),
                )
        });

        div()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .pb(px(16.0))
            .when_some(error, |d, error| {
                d.child(div().text_size(px(13.0)).text_color(Theme::status_error()).child(error))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(section_header(
                        "icons/solar-settings-bold-duotone.svg",
                        tr("creatorPanel.streamSettings").into(),
                        tr("creatorPanel.streamSettingsDesc").into(),
                    ))
                    .child(
                        div()
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(alpha(Theme::surface_overlay(), 0.4))
                            .overflow_hidden()
                            .child(div().px(px(16.0)).pt(px(16.0)).pb(px(12.0)).border_b_1().border_color(Theme::border_default()).child(plat_row))
                            .child(div().px(px(16.0)).py(px(16.0)).child(self.ss_creator_connection(cx))),
                    ),
            )
            .children(live)
            .children(preview)
            .into_any_element()
    }
}

/// `getEmbedUrl` of `LiveFeed.tsx`: the player page of a channel.
fn embed_url(platform: &str, channel: &str) -> Option<String> {
    let name = channel.trim().trim_start_matches('@');
    if name.is_empty() {
        return None;
    }
    Some(match platform {
        "twitch" => format!("https://player.twitch.tv/?channel={name}&parent=localhost"),
        "kick" => format!("https://player.kick.com/{name}"),
        "youtube" => format!("https://www.youtube.com/embed/live_stream?channel={name}"),
        _ => return None,
    })
}
