//! App channels (`type == "app"`): `AppChannelView.tsx`, `AppChannelLoading.tsx` and `AppNotificationInbox.tsx`.
//!
//! The channel launches its application through the platform (`apps.appsAPI.launch`) and runs it in the native app
//! host (`video/app_host.rs`, page `tools/app-host.js`); the bridge calls are answered in `app_bridge.rs`. Loading, the
//! error card with "Tekrar dene", the chat panel, the version dialog (`channel_settings/app_binding.rs`) and the
//! notification inbox dialog follow the web view.
use crate::home::HomeView;
use crate::rest::apps::{AppInboxRow, AppLaunch};
use crate::theme::Theme;
use crate::ui::dialog::{dialog_description, dialog_title, Dialog};
use crate::ui::icon;
use crate::ui::tooltip::SimpleTooltip;
use gpui::{div, prelude::*, px, AnyElement, Bounds, Context, FontWeight, Pixels, SharedString};
use std::{cell::Cell, rc::Rc};

/// The `useState`s and refs of `AppChannelView`.
pub(crate) struct AppChannel {
    pub(crate) guild: String,
    pub(crate) channel: String,
    /// The page of this view in the native host (`video/app_host.rs`).
    pub(crate) session: u64,
    pub(crate) launch: Option<AppLaunch>,
    /// The first launch of the view: a later one must be the same release.
    pub(crate) release: Option<AppLaunch>,
    pub(crate) ticket: String,
    pub(crate) loading: bool,
    pub(crate) error: String,
    pub(crate) chat_open: bool,
    pub(crate) menu_open: bool,
    pub(crate) frame_loaded: bool,
    /// `rooms`: the rooms the app joined (their ids pin the launch).
    pub(crate) rooms: Vec<String>,
    /// `roomSelection`: a room of another version the view reopens on.
    pub(crate) room_selection: Option<(String, String)>,
    pub(crate) retry: u32,
    pub(crate) refreshing: Option<Vec<crate::app_bridge::Waiter>>,
    pub(crate) last_theme: String,
    pub(crate) opened_at: Option<std::time::Instant>,
    /// The event socket of the channel (`events`).
    pub(crate) transport: Option<crate::app_transport::Handle>,
    /// `voiceRequest`: the consent the app waits for.
    pub(crate) voice_request: Option<crate::app_bridge::VoiceRequest>,
    /// `pendingVoice`
    pub(crate) voice_pending: bool,
    /// `ownedVoice`: the voice channel the app joined.
    pub(crate) owned_voice: Option<String>,
    pub(crate) voice_timer: Option<gpui::Task<()>>,
}

/// The notification dialog (`AppNotificationInbox`).
#[derive(Default)]
pub(crate) struct AppInbox {
    rows: Vec<AppInboxRow>,
    error: String,
}

impl HomeView {
    /// `(guild id, channel id)` of the open server channel when it is an app channel.
    pub(crate) fn open_app_scope(&self) -> Option<(String, String)> {
        let state = self.server.as_ref()?;
        let open = state.channel.as_deref()?;
        let crate::home::Fetch::Ready(categories) = &state.channels else { return None };
        let is_app = categories
            .iter()
            .flat_map(|category| category.channels.iter())
            .any(|channel| channel.id == open && channel.channel_type == "app");
        if !is_app {
            return None;
        }
        let guild = self.data().and_then(|data| data.guilds.get(state.guild)).map(|guild| guild.id.clone())?;
        Some((guild, open.to_owned()))
    }

    pub(crate) fn app_uses_floating_chat(&self) -> bool {
        self.open_app_scope().is_some_and(|(guild, _)| {
            self.moderation_allows(crate::moderation_ui::Action::AppUse, Some(&guild))
        })
    }

    /// Sidebar actions and message jumps can open chat before the app has launched.
    pub(crate) fn set_app_chat_open(&mut self, open: bool, cx: &mut Context<Self>) {
        let Some((guild, channel)) = self.open_app_scope() else { return };
        if open {
            if !self.moderation_allows(crate::moderation_ui::Action::AppUse, Some(&guild)) {
                return;
            }
            self.ensure_app_launch(guild.clone(), channel.clone(), cx);
        }
        if let Some(app) = self.app_channel.as_mut().filter(|app| app.guild == guild && app.channel == channel) {
            app.chat_open = open;
            cx.notify();
        }
    }

    /// Starts the view of the open app channel, once per channel.
    fn ensure_app_launch(&mut self, guild: String, channel: String, cx: &mut Context<Self>) {
        if self.app_channel.as_ref().is_some_and(|app| app.guild == guild && app.channel == channel) {
            return;
        }
        self.app_start(guild, channel, None, 0, cx);
    }

    /// `setRetry`: launches the channel again (the "Tekrar dene" button and a changed version binding).
    pub(crate) fn app_channel_reload(&mut self, guild: &str, channel: &str, cx: &mut Context<Self>) {
        let Some(app) = self.app_channel.as_ref().filter(|app| app.guild == guild && app.channel == channel) else {
            return;
        };
        // a version change keeps the pinned room: the view reopens when no room is joined
        if app.rooms.is_empty() {
            let retry = app.retry + 1;
            self.app_start(guild.to_owned(), channel.to_owned(), None, retry, cx);
        }
    }

    /// The channel content: the application area with its header (chat, options), the chat panel when it is open.
    pub(crate) fn app_pane(&mut self, chat: AnyElement, name: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some((guild, channel)) = self.open_app_scope() else { return chat };
        if let Some(notice) = self.moderation_action_notice(crate::moderation_ui::Action::AppUse, Some(&guild), cx) {
            return div().size_full().flex().flex_col().gap(px(8.0)).child(notice).child(chat).into_any_element();
        }
        self.ensure_app_launch(guild.clone(), channel.clone(), cx);
        let Some(app) = self.app_channel.as_ref() else { return chat };
        let (chat_open, menu_open) = (app.chat_open, app.menu_open);
        let can_manage = app.launch.as_ref().is_some_and(|launch| launch.context.permissions.can_manage);

        let body = if !app.error.is_empty() {
            // `role="alert"` card: the message and an underlined "Tekrar dene".
            let (g, c) = (guild.clone(), channel.clone());
            crate::video::app_host::park();
            div()
                .flex_1()
                .min_w_0()
                .p(px(24.0))
                .text_color(Theme::text_secondary())
                .child(SharedString::from(app.error.clone()))
                .child(
                    div()
                        .id("app-channel-retry")
                        .mt(px(12.0))
                        .cursor_pointer()
                        .underline()
                        .child(crate::i18n::tr("common.retry"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let retry = this.app_channel.as_ref().map_or(0, |app| app.retry + 1);
                            this.app_start(g.clone(), c.clone(), None, retry, cx);
                        })),
                )
                .into_any_element()
        } else if app.launch.is_some() && app.release.is_some() {
            self.app_surface()
        } else {
            app_loading()
        };

        let header_button = |id: &'static str, glyph: &'static str, active: bool| {
            div()
                .id(id)
                .size(px(32.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .cursor_pointer()
                .when(active, |d| d.bg(Theme::accent_subtle()))
                .hover(|s| s.bg(Theme::interactive_hover()))
                .child(icon(glyph, 16.0, if active { Theme::accent_primary_text() } else { Theme::text_secondary() }))
        };
        let ready = self.app_channel.as_ref().is_some_and(|app| app.launch.is_some() && app.error.is_empty());
        let header = div()
            .h(px(57.0))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.0))
            .mx(px(12.0))
            .mt(px(12.0))
            .px(px(12.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(Theme::surface_raised())
            .child(icon("icons/solar-widget-bold-duotone.svg", 20.0, Theme::text_secondary()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(Theme::text_primary())
                    .child(SharedString::from(name.to_owned())),
            )
            .child(
                header_button("app-channel-chat", "icons/solar-chat-round-dots-bold-duotone.svg", chat_open)
                    .simple_tooltip("app-channel-chat-tip", crate::i18n::tr(if chat_open { "server.closeChat" } else { "server.openChat" }))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let open = this.app_channel.as_ref().is_some_and(|app| app.chat_open);
                        this.set_app_chat_open(!open, cx);
                    })),
            )
            .when(ready, |header| {
                header.child(header_button("app-channel-menu", "icons/lucide-more-horizontal.svg", menu_open).on_click(
                    cx.listener(|this, _, _, cx| {
                        if let Some(app) = this.app_channel.as_mut() {
                            app.menu_open = !app.menu_open;
                            cx.notify();
                        }
                    }),
                ))
            });

        let item = |id: &'static str, glyph: &'static str, label: &'static str| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .cursor_pointer()
                .text_size(px(14.0))
                .text_color(Theme::text_primary())
                .hover(|s| s.bg(Theme::interactive_hover()))
                .child(icon(glyph, 16.0, Theme::text_secondary()))
                .child(label)
        };
        let menu = (menu_open && ready).then(|| {
            let mut menu = div()
                .id("app-channel-options")
                .absolute()
                .right(px(12.0))
                .top(px(76.0))
                .min_w(px(180.0))
                .flex()
                .flex_col()
                .p(px(4.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(Theme::surface_overlay())
                .shadow_lg()
                .occlude()
                // the native view cuts this rectangle out of its window
                .child(jubbio_ui::occluder::probe())
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    if let Some(app) = this.app_channel.as_mut() {
                        app.menu_open = false;
                        cx.notify();
                    }
                }));
            if can_manage {
                menu = menu.child(item("app-channel-version", "icons/lucide-layers.svg", crate::i18n::tr("appChannel.version")).on_click(
                    cx.listener(|this, _, _, cx| {
                        let Some(app) = this.app_channel.as_mut() else { return };
                        app.menu_open = false;
                        let (guild, channel) = (app.guild.clone(), app.channel.clone());
                        this.cs_app_binding_show(guild, channel, cx);
                    }),
                ));
            }
            menu.child(item("app-channel-inbox", "icons/lucide-bell.svg", "Uygulama bildirimleri").on_click(
                cx.listener(|this, _, _, cx| {
                    if let Some(app) = this.app_channel.as_mut() {
                        app.menu_open = false;
                    }
                    this.app_inbox_show(cx);
                }),
            ))
        });

        let binding = if self.channel_settings.is_none() { self.cs_app_binding_dialog(cx) } else { None };
        let dialogs = [self.app_notification_dialog(cx), binding, self.app_voice_dialog(cx)];
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .flex()
            .child(
                div().relative().flex_1().min_w_0().min_h_0().h_full().flex().flex_col()
                    .child(header)
                    .child(crate::voice::panel::floating_room_card(body))
                    .children(menu),
            )
            .children(chat_open.then_some(chat))
            .children(dialogs.into_iter().flatten())
            .into_any_element()
    }

    /// The application area: the native view is laid over it, with the loading state underneath until the frame loaded.
    fn app_surface(&self) -> AnyElement {
        let Some(app) = self.app_channel.as_ref() else { return div().into_any_element() };
        let (session, loaded) = (app.session, app.frame_loaded);
        let visible = self.app_native_visible();
        let area: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
        let measure = area.clone();
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .relative()
            .bg(Theme::surface_base())
            .child(gpui::canvas(move |bounds, _, _| measure.set(Some(bounds)), |_, _, _, _| {}).absolute().inset_0())
            // overlaid on the area, so it stays centred (a flow child collapses to the top)
            .children((!loaded).then(|| div().absolute().inset_0().flex().child(app_loading())))
            // the app host exists on Windows only
            .children((!cfg!(windows)).then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(Theme::surface_base())
                    .text_size(px(14.0))
                    .text_color(Theme::text_muted())
                    .child(crate::i18n::tr("appChannel.unsupported"))
            }))
            .child(
                gpui::canvas(
                    |_, _, _| {},
                    move |_, _, window, _cx| {
                        let Some(bounds) = area.get().filter(|bounds| {
                            visible && bounds.size.width > px(0.0) && bounds.size.height > px(0.0)
                        }) else {
                            return;
                        };
                        crate::video::app_host::place(window, session, bounds, loaded);
                    },
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }

    // --- AppNotificationInbox ---------------------------------------------------------------------------

    /// `show()`: opens the dialog and loads the unread notifications.
    pub(crate) fn app_inbox_show(&mut self, cx: &mut Context<Self>) {
        self.app_inbox = Some(AppInbox::default());
        cx.notify();
        self.run_in_background(
            |api| crate::rest::components::app::apps::app_notification_inbox::list_inbox(&api).map(|rows| rows.data),
            |this, result, cx| {
                let Some(inbox) = this.app_inbox.as_mut() else { return };
                match result {
                    Ok(rows) => inbox.rows = rows,
                    Err(_) => inbox.error = crate::i18n::tr("appChannel.notificationsFailed").to_owned(),
                }
                cx.notify();
            },
            cx,
        );
    }

    /// `read(row)`: marks it read and removes it; `open` also navigates to its channel.
    fn app_inbox_read(&mut self, row: AppInboxRow, open: bool, cx: &mut Context<Self>) {
        let id = row.id.clone();
        self.run_in_background(
            move |api| {
                crate::rest::components::app::apps::app_notification_inbox::mark_inbox_item_read(&api, &id).map(|_| ())
            },
            move |this, result, cx| {
                let Some(inbox) = this.app_inbox.as_mut() else { return };
                if result.is_err() {
                    inbox.error = crate::i18n::tr("appChannel.actionFailed").to_owned();
                    cx.notify();
                    return;
                }
                inbox.rows.retain(|item| item.id != row.id);
                if open {
                    this.app_inbox = None;
                    if let Some(index) = this.data().and_then(|d| d.guilds.iter().position(|g| g.id == row.guild_id)) {
                        this.select_by_user(Some(index), cx);
                        this.open_channel_by_user(row.channel_id.clone(), cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    /// The consent of `voice.join` ("Ses kanalına katıl").
    fn app_voice_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let app = self.app_channel.as_ref()?;
        let request = app.voice_request.as_ref()?;
        let app_name = app.launch.as_ref().map(|launch| launch.manifest.name.clone()).unwrap_or_default();
        let description = crate::i18n::format("appChannel.voiceRequest", &[("app", &app_name), ("channel", &request.name)]);
        let weak = cx.entity().downgrade();
        let button = |id: &'static str, label: &'static str| {
            div().id(id).px(px(16.0)).py(px(8.0)).rounded(px(4.0)).cursor_pointer().text_size(px(14.0)).child(label)
        };
        Some(
            Dialog::new("app-voice-dialog")
                .plain()
                .max_width(512.0)
                .on_dismiss(move |_, cx| {
                    let _ = weak.update(cx, |this, cx| this.app_voice_answer(false, cx));
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .p(px(24.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(dialog_title(crate::i18n::tr("appChannel.joinVoice"), 18.0))
                                .child(dialog_description(description, 14.0)),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(12.0))
                                .child(button("app-voice-cancel", crate::i18n::tr("server.giveUp")).text_color(Theme::text_primary()).on_click(
                                    cx.listener(|this, _, _, cx| this.app_voice_answer(false, cx)),
                                ))
                                .child(
                                    button("app-voice-accept", crate::i18n::tr("server.joinModal.join"))
                                        .bg(Theme::accent_primary())
                                        .text_color(Theme::on_accent_button())
                                        .on_click(cx.listener(|this, _, _, cx| this.app_voice_answer(true, cx))),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    fn app_notification_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let inbox = self.app_inbox.as_ref()?;
        let weak = cx.entity().downgrade();
        let mut list = div().id("app-inbox-list").max_h(px(384.0)).overflow_y_scroll().flex().flex_col().gap(px(12.0));
        for row in &inbox.rows {
            let (open_row, read_row) = (row.clone(), row.clone());
            let when = chrono::DateTime::parse_from_rfc3339(&row.created_at)
                .map(|time| crate::dates::date_time_seconds(&time.with_timezone(&chrono::Local)))
                .unwrap_or_else(|_| row.created_at.clone());
            let link = |id: String, label: &'static str| {
                div().id(SharedString::from(id)).cursor_pointer().text_size(px(14.0)).text_color(Theme::text_primary()).hover(|s| s.underline()).child(label)
            };
            list = list.child(
                div()
                    .flex_none()
                    .p(px(12.0))
                    .rounded(px(4.0))
                    .border_1()
                    .border_color(Theme::border_default())
                    .flex()
                    .flex_col()
                    .child(div().font_weight(FontWeight::BOLD).child(SharedString::from(row.title.clone())))
                    .child(div().text_size(px(14.0)).child(SharedString::from(row.body.clone())))
                    .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(SharedString::from(when)))
                    .child(
                        div()
                            .mt(px(8.0))
                            .flex()
                            .gap(px(12.0))
                            .child(link(format!("app-inbox-open-{}", row.id), crate::i18n::tr("linkDialog.open")).on_click(cx.listener(move |this, _, _, cx| {
                                this.app_inbox_read(open_row.clone(), true, cx)
                            })))
                            .child(link(format!("app-inbox-read-{}", row.id), "Okundu").on_click(cx.listener(
                                move |this, _, _, cx| this.app_inbox_read(read_row.clone(), false, cx),
                            ))),
                    ),
            );
        }
        let empty = inbox.error.is_empty() && inbox.rows.is_empty();
        Some(
            Dialog::new("app-inbox-dialog")
                .plain()
                .max_width(512.0)
                .on_dismiss(move |_, cx| {
                    let _ = weak.update(cx, |this, cx| {
                        this.app_inbox = None;
                        cx.notify();
                    });
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .p(px(24.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(dialog_title("Uygulama bildirimleri", 18.0))
                                .child(dialog_description(crate::i18n::tr("appChannel.unreadAlerts"), 14.0)),
                        )
                        .children((!inbox.error.is_empty()).then(|| {
                            div().text_size(px(14.0)).text_color(Theme::text_primary()).child(SharedString::from(inbox.error.clone()))
                        }))
                        .child(list)
                        .children(empty.then(|| div().text_size(px(14.0)).child(crate::i18n::tr("appChannel.noNotifications")))),
                )
                .into_any_element(),
        )
    }
}

/// `AppChannelLoading`: a spinner and "Uygulama açılıyor…".
fn app_loading() -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .bg(Theme::surface_base())
        .p(px(24.0))
        .child(crate::ui::spinner("app-channel-loading", 32.0, Theme::accent_primary()))
        .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(crate::i18n::tr("appChannel.opening")))
        .into_any_element()
}
