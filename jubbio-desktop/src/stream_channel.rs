//! Stream channel of a server (React `StreamPanel`): the creator's live player beside the
//! server or platform chat. Both media surfaces reuse the native WebView host from Feed.
use crate::{home::HomeView, theme::Theme, ui::icon};
use gpui::{div, prelude::*, px, AnyElement, Bounds, Context, FontWeight, Pixels, SharedString, Window};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ChatTab {
    Guild,
    Platform,
}

pub(crate) struct StreamPanel {
    guild: String,
    room: String,
    request: Option<u64>,
    loading: bool,
    platform: String,
    channel: String,
    live: bool,
    live_update_during_load: bool,
    title: String,
    chat_visible: bool,
    chat_tab: ChatTab,
}

impl StreamPanel {
    pub(crate) fn set_live(&mut self, guild: &str, live: bool) {
        if self.guild == guild && self.request.is_some() {
            self.live = live;
            self.live_update_during_load |= self.loading;
        }
    }
}

impl HomeView {
    pub(crate) fn reveal_stream_chat_for_jump(&mut self) {
        if self.open_stream_scope().is_some() {
            if let Some(panel) = self.stream_panel.as_mut() {
                panel.chat_visible = true;
                panel.chat_tab = ChatTab::Guild;
            }
        }
    }

    /// Guild and room IDs of the open stream channel.
    fn open_stream_scope(&self) -> Option<(String, String)> {
        let state = self.server.as_ref()?;
        let open = state.channel.as_deref()?;
        let crate::home::Fetch::Ready(categories) = &state.channels else { return None };
        let is_stream = categories
            .iter()
            .flat_map(|category| category.channels.iter())
            .any(|channel| channel.id == open && channel.channel_type == "stream");
        if !is_stream {
            return None;
        }
        self.data().and_then(|data| data.guilds.get(state.guild)).map(|guild| (guild.id.clone(), open.to_owned()))
    }

    pub(crate) fn stream_native_visible_scope(&self) -> bool {
        self.open_stream_scope().is_some()
    }

    /// True while a stream channel is open and nothing covers the window, so the native player
    /// view may stay on screen.
    pub(crate) fn stream_native_visible(&self) -> bool {
        self.native_surface_clear() && self.open_stream_scope().is_some()
    }

    pub(crate) fn invalidate_stream_settings(&mut self) {
        if let Some(panel) = self.stream_panel.as_mut() {
            panel.request = None;
        }
    }

    fn ensure_stream_settings(&mut self, guild: String, room: String, cx: &mut Context<Self>) {
        if self.stream_panel.as_ref().is_some_and(|panel| {
            panel.guild == guild && panel.room == room && panel.request.is_some()
        }) {
            return;
        }
        let (chat_visible, chat_tab) = self.stream_panel.as_ref()
            .map(|panel| (panel.chat_visible, panel.chat_tab))
            .unwrap_or((true, ChatTab::Guild));
        let request = crate::navigation::next_request_epoch();
        self.stream_panel = Some(StreamPanel {
            guild: guild.clone(),
            room,
            request: Some(request),
            loading: true,
            platform: String::new(),
            channel: String::new(),
            live: false,
            live_update_during_load: false,
            title: String::new(),
            chat_visible,
            chat_tab,
        });
        self.run_in_background(
            move |api| crate::rest::creators::get_creator_settings(&api, &guild),
            move |this, result, cx| {
                let Some(panel) = this.stream_panel.as_mut().filter(|panel| panel.request == Some(request)) else { return };
                panel.loading = false;
                if let Ok(settings) = result {
                    panel.platform = settings.stream_platform.unwrap_or_default();
                    panel.channel = settings.stream_channel.unwrap_or_default();
                    if !panel.live_update_during_load {
                        panel.live = settings.is_live;
                    }
                    panel.title = settings.stream_title.unwrap_or_default();
                }
                cx.notify();
            },
            cx,
        );
    }

    /// The stream channel content: player on the left, the selected chat on the right.
    pub(crate) fn stream_pane(&mut self, chat: AnyElement, channel_name: &str, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((guild, room)) = self.open_stream_scope() else { return chat };
        self.ensure_stream_settings(guild, room, cx);
        let visible = self.native_surface_clear();
        let Some(panel) = self.stream_panel.as_ref() else { return chat };
        let embed = crate::stream_embed::StreamEmbed::new(
            &panel.platform, &panel.channel, true, crate::i18n::tr("home.chat"),
        ).map(|embed| embed.with_chat_corner_radius(6));
        let platform_url = embed.as_ref().and_then(|embed| embed.chat_url());
        let native_chat = crate::video::supports_native_stream_chat(window);
        let platform_selected = panel.chat_tab == ChatTab::Platform && platform_url.is_some();
        let show_platform = panel.chat_visible && platform_selected && native_chat;
        let live = panel.live;
        let source = if !visible || panel.loading {
            None
        } else if live {
            embed.and_then(|embed| embed.to_source())
        } else if show_platform {
            embed.and_then(|embed| embed.chat_only_source())
        } else {
            None
        };
        if source.is_none() {
            crate::video::hide_stream();
        }
        let (chat_visible, live, loading) = (panel.chat_visible, panel.live, panel.loading);
        let title = if panel.title.is_empty() { channel_name.to_owned() } else { panel.title.clone() };
        let configured = !panel.platform.is_empty() && !panel.channel.is_empty();

        let message = if loading {
            None
        } else if !configured {
            Some(crate::i18n::tr("stream.notConfigured"))
        } else if !live {
            Some(crate::i18n::tr("stream.offline"))
        } else {
            None
        };

        let area: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
        let chat_area: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
        let measure = area.clone();
        let mut player = div()
            .flex_1()
            .min_h_0()
            .relative()
            .bg(crate::theme::tw::black())
            .child(gpui::canvas(move |bounds, _, _| measure.set(Some(bounds)), |_, _, _, _| {}).absolute().inset_0())
            .children(message.map(|text| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(crate::theme::alpha(crate::theme::tw::white(), 0.4))
                    .child(SharedString::from(text))
            }));
        if let Some(source) = source {
            let chat_area = chat_area.clone();
            player = player.child(
                gpui::canvas(
                    |_, _, _| {},
                    move |_, _, window, cx| {
                        let Some(bounds) = area.get() else { return };
                        let chat_bounds = chat_area.get();
                        let clip = if live {
                            window.content_mask().bounds
                        } else if let Some(chat_bounds) = chat_bounds {
                            // The sidebar clip leaves the offline player entirely outside the visible area.
                            chat_bounds
                        } else {
                            return;
                        };
                        crate::video::place_stream(window, cx, &source, bounds, clip, chat_bounds);
                    },
                )
                .absolute()
                .inset_0(),
            );
        }

        // The web overlays these on the iframe; a native view always paints above the UI, so they
        // sit in a strip over the player instead.
        let bar = div()
            .flex_none()
            .h(px(44.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .bg(Theme::surface_raised())
            .when(live, |bar| {
                bar.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(10.0))
                        .py(px(4.0))
                        .rounded(px(8.0))
                        .bg(crate::theme::alpha(crate::theme::tw::black(), 0.6))
                        .child(div().size(px(8.0)).rounded(px(999.0)).bg(crate::theme::tw::red_500()))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(crate::theme::tw::white())
                                .child(crate::i18n::tr("creatorPanel.liveBadge")),
                        ),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(title)),
            )
            .child(
                div()
                    .id("stream-chat-toggle")
                    .size(px(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .hover(|style| style.bg(Theme::interactive_hover()))
                    .child(icon(
                        "icons/solar-chat-round-bold-duotone.svg",
                        20.0,
                        if chat_visible { Theme::accent_primary_text() } else { Theme::text_tertiary() },
                    ))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(panel) = this.stream_panel.as_mut() {
                            panel.chat_visible = !panel.chat_visible;
                            cx.notify();
                        }
                    })),
            );

        let tabs = platform_url.as_ref().map(|_| {
            let (label, glyph, color) = if panel.platform == "kick" {
                ("Kick", "icons/simple-kick.svg", gpui::rgb(0x53FC18))
            } else {
                ("Twitch", "icons/simple-twitch.svg", gpui::rgb(0x9146FF))
            };
            let tab = |id, label: SharedString, glyph, color, tab| {
                let selected = (tab == ChatTab::Platform) == platform_selected;
                div().id(id).min_w_0().flex().items_center().justify_center()
                    .gap(px(8.0)).h(px(34.0)).rounded(px(6.0)).cursor_pointer()
                    .when(selected, |tab| tab.bg(Theme::surface_raised()))
                    .text_size(px(13.0)).font_weight(FontWeight::MEDIUM)
                    .text_color(if selected { Theme::text_primary() } else { Theme::text_muted() })
                    .hover(|style| style.bg(Theme::interactive_hover()))
                    .child(icon(glyph, 14.0, if selected { color } else { Theme::text_muted() }))
                    .child(div().min_w_0().truncate().child(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(panel) = this.stream_panel.as_mut() {
                            panel.chat_tab = tab;
                            cx.notify();
                        }
                    }))
            };
            div().w_full().flex_none().flex().p(px(8.0)).border_b_1().border_color(Theme::border_subtle()).child(
                div().flex_1().min_w_0().grid().grid_cols(2)
                    .gap(px(4.0)).p(px(4.0)).rounded(px(8.0)).bg(Theme::surface_inset())
                    .child(tab("stream-chat-guild", crate::i18n::tr("stream.guildChat").into(),
                        "icons/solar-chat-round-bold-duotone.svg", Theme::text_secondary(), ChatTab::Guild))
                    .child(tab("stream-chat-platform", label.into(), glyph, color.into(), ChatTab::Platform)),
            )
        });
        let chat_content = if !platform_selected {
            chat
        } else if native_chat {
            div().flex_1().min_h_0().min_w_0().relative().mx(px(12.0)).my(px(8.0))
                .child(gpui::canvas(move |bounds, _, _| chat_area.set(Some(bounds)), |_, _, _, _| {}).absolute().inset_0())
                .into_any_element()
        } else {
            div().flex_1().flex().items_center().justify_center()
                .children(platform_url.map(|url| {
                    crate::ui::DialogButton::new("stream-platform-chat-browser", crate::i18n::tr("stream.openPlatformChat"))
                        .on_click(move |_, _, cx| cx.open_url(&url))
                }))
                .into_any_element()
        };

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .child(div().flex_1().min_w_0().h_full().flex().flex_col().child(bar).child(player))
            .when(chat_visible, |row| {
                row.child(
                    div()
                        .w(px(420.0))
                        .min_w_0()
                        .flex_none()
                        .h_full()
                        .flex()
                        .flex_col()
                        .border_l_1()
                        .border_color(Theme::border_subtle())
                        .when(!platform_selected, |sidebar| sidebar.bg(Theme::surface_raised()))
                        .children(tabs)
                        .child(div().w_full().flex_1().min_h_0().min_w_0().flex().flex_col().child(chat_content)),
                )
            })
            .into_any_element()
    }
}
