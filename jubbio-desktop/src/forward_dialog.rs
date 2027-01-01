//! The forward-message dialog (`components/app/message/ForwardMessageDialog.tsx`): pick a target
//! (an open DM, or a writable channel inside a joined server) and forward the current message to
//! it. React mounts this dialog only from a SERVER channel (`{forwardMessage && guildId && ...}`
//! in `Chat.tsx`), so the source is always a guild channel; the message carries its own
//! `guild_id` / `channel_id` as the forward source.
//!
//! Two views, exactly like React:
//!   * main list — the open DMs (first 15) + the joined servers; clicking a DM forwards to it,
//!     clicking a server drills into its channel list.
//!   * channel list — the selected server's writable channels, grouped by category; clicking a
//!     channel forwards to it. A "back" button returns to the main list.
//! A search box filters the visible view. The message preview (author + content) sits above the
//! list. Forwarding a target shows a spinner on that row and disables the others; success closes
//! the dialog, a failure just clears the loading state (React swallows the error).
//!
//! Dialog shell reuses the plain `Dialog` layer pattern of `report_dialog.rs` / `create_group.rs`;
//! the scrollable middle region follows `create_group.rs`'s `cg-members` trap workaround — the
//! `overflow_y_scroll` div is NOT a flex container, it holds a single non-flex child that stacks
//! the rows at their intrinsic height, so content > viewport and the wheel scrolls.
use crate::app_api::AppApi;
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::message::forward_message;
use crate::theme::{alpha, Theme};
use crate::ui::dialog::{dialog_description, dialog_title, Dialog};
use crate::ui::icon;
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, MouseButton, SharedString};

/// A forward target: a DM channel or a guild channel.
#[derive(Clone)]
enum Target {
    /// Forward to an open DM: its channel id.
    Dm { channel_id: String },
    /// Forward to a guild channel: the channel id and its guild id.
    Channel { channel_id: String, guild_id: String },
}

impl Target {
    /// The key used to mark the in-flight row (React's `selectedTarget`): DMs are prefixed so a DM
    /// and a channel never collide.
    fn key(&self) -> String {
        match self {
            Target::Dm { channel_id, .. } => format!("dm-{channel_id}"),
            Target::Channel { channel_id, .. } => channel_id.clone(),
        }
    }
}

/// Open/close + transient UI state of the forward dialog.
pub struct ForwardState {
    /// The message being forwarded: its source guild + channel + id, and the preview fields.
    pub source_guild_id: String,
    pub source_channel_id: String,
    pub message_id: String,
    pub(crate) tuval: Option<(u64, std::sync::Arc<Vec<u8>>)>,
    pub author_name: String,
    pub author_avatar: Option<String>,
    pub content: String,
    has_stickers: bool,
        sticker_sources: Vec<String>,
    /// Search box (lower-cased query mirrored on each edit).
    pub search: Entity<TextInput>,
    pub query: String,
    /// `Some(guild_id)` while drilled into a server's channel list; `None` on the main list.
    pub guild: Option<String>,
    /// The guild name shown in the header subtitle while drilled in.
    pub guild_name: String,
    /// The in-flight target key while a forward is running (disables the list, spins that row).
    pub loading: Option<String>,
    /// Scroll handle for the middle list region.
    pub scroll: gpui::ScrollHandle,
}

impl ForwardState {
    pub fn new(
        source_guild_id: String,
        source_channel_id: String,
        message_id: String,
        author_name: String,
        author_avatar: Option<String>,
        content: String,
        has_stickers: bool,
        sticker_sources: Vec<String>,
        cx: &mut Context<HomeView>,
    ) -> Self {
        let search = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("chat.forwardSearchAll"), false, cx)
                .with_placeholder_alpha(1.0)
        });
        cx.subscribe(&search, |this, input, _: &Edited, cx| {
            if let Some(state) = this.forward.as_mut() {
                state.query = input.read(cx).text().to_lowercase();
                cx.notify();
            }
        })
        .detach();
        Self {
            source_guild_id,
            source_channel_id,
            message_id,
            tuval: None,
            author_name,
            author_avatar,
            content,
            has_stickers,
            sticker_sources,
            search,
            query: String::new(),
            guild: None,
            guild_name: String::new(),
            loading: None,
            scroll: gpui::ScrollHandle::new(),
        }
    }
}

impl HomeView {
    /// Opens the forward dialog for the given message. React only offers forwarding from a server
    /// channel, so this no-ops for a message without a source guild (a DM message).
    pub(crate) fn open_forward(&mut self, message: &crate::app_api::Message, cx: &mut Context<Self>) {
        if crate::chat::conversation_tools::is_private(message) { return; }
        if message.guild_id.is_empty() {
            return;
        }
        let (author_name, author_avatar) = match message.author.as_ref() {
            Some(user) => {
                let name = if user.display_name.as_deref().is_some_and(|name| !name.is_empty()) {
                    user.display_name.clone().unwrap_or_default()
                } else {
                    user.username.clone()
                };
                (name, user.avatar_url.clone())
            }
            None => (String::new(), None),
        };
        self.forward = Some(ForwardState::new(
            message.guild_id.clone(),
            message.channel_id.clone(),
            message.id.clone(),
            author_name,
            author_avatar,
            message.content.clone(),
            !message.sticker_items.is_empty(),
            message.sticker_items.iter().filter_map(|s| s.source_guild().map(str::to_owned)).collect(),
            cx,
        ));
        cx.notify();
    }

    pub(crate) fn close_forward(&mut self, cx: &mut Context<Self>) {
        if self.forward.is_some() {
            self.forward = None;
            cx.notify();
        }
    }

    /// Drill into a server's channel list (React `goToGuild`): switch the view and kick off a
    /// background channel fetch when the store has none yet.
    fn forward_open_guild(&mut self, guild_id: String, cx: &mut Context<Self>) {
        let name = self
            .data()
            .and_then(|data| data.guilds.iter().find(|g| g.id == guild_id))
            .map(|g| g.name.clone())
            .unwrap_or_default();
        if let Some(state) = self.forward.as_mut() {
            state.guild = Some(guild_id.clone());
            state.guild_name = name;
            state.query.clear();
            state.search.update(cx, |input, cx| input.clear(cx));
        }
        // React loads the guild's channels on demand if the store has none. Fetch in the
        // background so the list fills in; the store already holds them from the READY snapshot
        // in the common case.
        let has = self.known_channels(&guild_id).is_some_and(|list| !list.is_empty());
        if !has {
            if let Some(session) = self.data().map(|d| d.session.clone()) {
                let gid = guild_id.clone();
                let generation = self.realtime.generation;
                let revision = self.channel_sync.room_revision(&guild_id);
                let work = cx.background_spawn(async move {
                    let api = AppApi::for_session(session, 0)?;
                    api.list_channels(&gid)
                });
                cx.spawn(async move |this, cx| {
                    let result = work.await;
                    let _ = this.update(cx, |this, cx| {
                        if let Ok(categories) = result {
                            if this.realtime.generation != generation || this.channel_sync.room_revision(&guild_id) != revision {
                                return;
                            }
                            this.channel_sync.finish(&guild_id, Some(categories), std::time::Instant::now());
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    /// Back to the main list (React `goBack`).
    fn forward_go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.forward.as_mut() {
            state.guild = None;
            state.guild_name.clear();
            state.query.clear();
            state.search.update(cx, |input, cx| input.clear(cx));
        }
        cx.notify();
    }

    /// Forward the message to a target (React `handleForward`): mark the row in-flight, call the
    /// REST endpoint, close on success, clear the loading state on failure.
    fn forward_to(&mut self, target: Target, cx: &mut Context<Self>) {
        let scope = match &target { Target::Dm { .. } => None, Target::Channel { guild_id, .. } => Some(guild_id.as_str()) };
        if !self.guard_message_moderation(scope, cx) { return; }
        let Some(state) = self.forward.as_ref() else { return };
        if state.loading.is_some() {
            return;
        }
        let Some(session) = self.data().map(|d| d.session.clone()) else { return };
        let tuval = state.tuval.clone();
        if let Some((token, _)) = &tuval {
            if !self.tuval_forward_active(*token) {
                self.close_forward(cx);
                return;
            }
            if let Target::Channel { guild_id, channel_id } = &target {
                if !self.current_room(guild_id, channel_id).is_some_and(|channel| self.tuval_target_allowed(guild_id, &channel)) {
                    return;
                }
            }
        }
        let source_guild = state.source_guild_id.clone();
        let source_channel = state.source_channel_id.clone();
        let message_id = state.message_id.clone();
        let key = target.key();
        if let Some(state) = self.forward.as_mut() {
            state.loading = Some(key);
        }
        cx.notify();

        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            if let Some((_, bytes)) = tuval {
                let (guild, channel) = match &target {
                    Target::Dm { channel_id } => (None, channel_id),
                    Target::Channel { guild_id, channel_id } => (Some(guild_id.as_str()), channel_id),
                };
                return crate::shared_guild_actions::send_png(&api, guild, channel, &bytes);
            }
            match target {
                Target::Dm { channel_id } => {
                    forward_message(&api, &source_guild, &source_channel, &message_id, &channel_id, None)
                }
                Target::Channel { channel_id, guild_id } => {
                    forward_message(&api, &source_guild, &source_channel, &message_id, &channel_id, Some(&guild_id))
                }
            }
            .map(|_| ())
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(()) => this.close_forward(cx),
                Err(_) => {
                    if let Some(state) = this.forward.as_mut() {
                        state.loading = None;
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A target row: avatar/icon chip, name, and the trailing spinner (in-flight) or forward arrow.
    fn forward_row(
        &mut self,
        id: SharedString,
        key: String,
        leading: AnyElement,
        name: String,
        trailing_icon: Option<AnyElement>,
        target: Target,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let loading = self.forward.as_ref().and_then(|s| s.loading.clone());
        let is_loading = loading.as_deref() == Some(key.as_str());
        let disabled = loading.is_some();
        let group = SharedString::from(format!("{id}-grp"));
        div()
            .id(id)
            .group(group.clone())
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(12.0))
            .py(px(10.0))
            .rounded(px(12.0))
            .when(is_loading, |d| d.bg(Theme::accent_subtle()))
            .when(!disabled, |d| d.cursor_pointer().when(!is_loading, |d| d.hover(|s| s.bg(Theme::interactive_muted()))))
            .child(leading)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.0))
                    .line_height(px(20.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_primary())
                    .child(SharedString::from(name)),
            )
            .children(trailing_icon)
            .child(if is_loading {
                crate::ui::spinner("forward-row-spinner", 16.0, Theme::accent_primary_text()).into_any_element()
            } else {
                // The forward arrow fades/slides in on row hover (React's group-hover reveal).
                div()
                    .flex_none()
                    .opacity(0.0)
                    .group_hover(group.clone(), |s| s.opacity(1.0))
                    .child(icon("icons/lucide-forward.svg", 14.0, Theme::text_muted()))
                    .into_any_element()
            })
            .when(!disabled, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| this.forward_to(target.clone(), cx)))
            })
    }

    /// A small uppercase section label (React's `text-[11px] font-semibold uppercase`).
    fn forward_section(&self, text: SharedString) -> gpui::Div {
        div()
            .px(px(8.0))
            .pt(px(8.0))
            .pb(px(4.0))
            .text_size(px(11.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_muted())
            .child(text)
    }

    /// The empty-state block (React `emptyState`).
    fn forward_empty(&self) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.0))
            .py(px(48.0))
            .px(px(16.0))
            .child(
                div()
                    .size(px(48.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .child(icon("icons/solar-ghost-bold-duotone.svg", 24.0, Theme::text_muted())),
            )
            .child(
                div()
                    .text_size(px(14.0))
                    .text_color(Theme::text_tertiary())
                    .child(SharedString::from(crate::i18n::tr("chat.forwardNoChannels"))),
            )
    }

    /// The forward dialog overlay: `None` when closed.
    pub(crate) fn forward_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tuval = self.forward.as_ref()?.tuval.as_ref().map(|(token, _)| *token);
        if tuval.is_some_and(|token| !self.tuval_forward_active(token)) {
            self.forward = None;
            return None;
        }
        // Pull everything out of `state` up front so the immutable borrow of `self.forward` ends
        // here; the body builders below take `&mut self` (via `self.avatar(...)`).
        let (in_guild, guild_name, query, search_input, author_name, author_avatar, content, scroll) = {
            let state = self.forward.as_ref()?;
            (
                state.guild.clone(),
                state.guild_name.clone(),
                state.query.clone(),
                state.search.clone(),
                state.author_name.clone(),
                state.author_avatar.clone(),
                state.content.clone(),
                state.scroll.clone(),
            )
        };
        let this = cx.entity();

        // Header: title + (guild name when drilled in, else the generic description).
        let subtitle = if in_guild.is_some() {
            guild_name.clone()
        } else {
            crate::i18n::tr("chat.forwardDesc").to_owned()
        };
        let header = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(4.0))
            .pl(px(20.0))
            .pr(px(56.0))
            .pt(px(20.0))
            .pb(px(16.0))
            .child(dialog_title(crate::i18n::tr(if tuval.is_some() { "tuval.send" } else { "chat.forwardMessage" }), 18.0))
            .child(dialog_description(SharedString::from(subtitle), 14.0));

        // Search field.
        let focus_input = search_input.clone();
        let has_query = !query.is_empty();
        let placeholder_key = if in_guild.is_some() {
            "chat.forwardSearchChannel"
        } else {
            "chat.forwardSearchAll"
        };
        // The TextInput already carries its own placeholder set in `new`; swap it so the hint
        // matches the current view (channel vs. everything).
        search_input
            .update(cx, |input, cx| input.set_placeholder(crate::i18n::tr(placeholder_key), cx));
        let clear_input = search_input.clone();
        let clear_this = this.clone();
        let field = div().px(px(16.0)).py(px(12.0)).child(
            div()
                .id("forward-field")
                .h(px(40.0))
                .w_full()
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(12.0))
                .rounded(px(12.0))
                .bg(alpha(Theme::surface_inset(), 0.4))
                .hover(|s| s.bg(Theme::interactive_muted()))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| focus_input.read(cx).focus(window))
                .child(icon("icons/solar-magnifer-bold-duotone.svg", 16.0, Theme::text_muted()))
                .child(div().flex_1().min_w_0().child(search_input))
                .when(has_query, |d| {
                    d.child(
                        div()
                            .id("forward-clear")
                            .flex_none()
                            .cursor_pointer()
                            .child(icon("icons/lucide-x.svg", 16.0, Theme::text_muted()))
                            .on_click(move |_, _, cx| {
                                clear_input.update(cx, |input, cx| input.clear(cx));
                                clear_this.update(cx, |view, cx| {
                                    if let Some(state) = view.forward.as_mut() {
                                        state.query.clear();
                                    }
                                    cx.notify();
                                });
                            }),
                    )
                }),
        );

        // Message preview (author avatar + name + two-line content).
        let preview = {
            let name = author_name.clone();
            let avatar = author_avatar.clone();
            let content = content.clone();
            let face = self.avatar(avatar.as_deref(), &name, 24.0, 10.0, cx);
            div().px(px(16.0)).pb(px(8.0)).child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(10.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_overlay(), 0.3))
                    .child(div().size(px(24.0)).flex_none().mt(px(2.0)).overflow_hidden().rounded_full().child(face))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(name)),
                            )
                            .child(
                                div()
                                    .max_h(px(32.0))
                                    .overflow_hidden()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(SharedString::from(content)),
                            ),
                    ),
            )
        };

        // The scrollable body: either the channel list (drilled in) or the main DM+server list.
        let body = if let Some(guild_id) = in_guild.clone() {
            self.forward_channel_body(&guild_id, &query, cx)
        } else {
            self.forward_main_body(&query, cx)
        };

        // Footer: "back to servers" while drilled in, else "cancel".
        let footer = if in_guild.is_some() {
            let back = this.clone();
            div()
                .flex_none()
                .px(px(16.0))
                .py(px(12.0))
                .border_t_1()
                .border_color(Theme::border_subtle())
                .child(
                    div()
                        .id("forward-back")
                        .h(px(40.0))
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(6.0))
                        .rounded(px(12.0))
                        .bg(alpha(Theme::surface_inset(), 0.4))
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::interactive_muted()))
                        .child(icon("icons/lucide-arrow-left.svg", 16.0, Theme::text_secondary()))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .child(SharedString::from(crate::i18n::tr("chat.forwardServers"))),
                        )
                        .on_click(move |_, _, cx| {
                            back.update(cx, |view, cx| view.forward_go_back(cx));
                        }),
                )
        } else {
            let cancel = this.clone();
            div()
                .flex_none()
                .px(px(16.0))
                .py(px(12.0))
                .border_t_1()
                .border_color(Theme::border_subtle())
                .child(
                    div()
                        .id("forward-cancel")
                        .h(px(40.0))
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(12.0))
                        .bg(alpha(Theme::surface_inset(), 0.4))
                        .cursor_pointer()
                        .hover(|s| s.bg(Theme::interactive_muted()))
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_secondary())
                                .child(SharedString::from(crate::i18n::tr("common.cancel"))),
                        )
                        .on_click(move |_, _, cx| {
                            cancel.update(cx, |view, cx| view.close_forward(cx));
                        }),
                )
        };

        // Scrollable middle: the `overflow_y_scroll` div is NOT flex (cg-members trap), it holds a
        // single non-flex child that stacks sections at intrinsic height so content > viewport.
        let middle = div()
            .relative()
            .max_h(px(380.0))
            .child(
                div()
                    .id("forward-scroll")
                    .max_h(px(380.0))
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .child(div().px(px(8.0)).pb(px(8.0)).child(body)),
            )
            .child(crate::ui::scrollbar::div_scrollbar("forward-scrollbar", &scroll));

        let dismiss = this.clone();
        Some(
            Dialog::new("forward")
                .plain()
                .priority(if tuval.is_some() { 300 } else { 210 })
                .max_width(420.0)
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |view, cx| view.close_forward(cx));
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_h_0()
                        .max_h(px(640.0))
                        .child(header)
                        .child(field)
                        .child(preview)
                        .child(middle)
                        .child(footer),
                )
                .into_any_element(),
        )
    }

    /// Main list body: the open DMs (first 15) + the joined servers, filtered by the query.
    fn forward_main_body(&mut self, query: &str, cx: &mut Context<Self>) -> AnyElement {
        let Some(data) = self.data() else { return div().into_any_element() };

        // DMs: keep only the ones with a participant or a group (React's filter), then by name.
        let mut dms: Vec<(String, String, Option<String>, bool)> = Vec::new();
        for dm in &data.dms {
            if dm.participant.is_none() && !dm.is_group {
                continue;
            }
            let name = crate::home::dm_title(dm);
            if !query.is_empty() && !name.to_lowercase().contains(query) {
                continue;
            }
            let avatar = if dm.is_group { dm.icon.clone() } else { dm.participant.as_ref().and_then(|p| p.avatar_url.clone()) };
            dms.push((dm.channel_id.clone(), name, avatar, dm.is_group));
        }
        dms.truncate(15);

        // Servers filtered by name.
        let servers: Vec<(String, String, Option<String>)> = data
            .guilds
            .iter()
            .filter(|g| query.is_empty() || g.name.to_lowercase().contains(query))
            .map(|g| (g.id.clone(), g.name.clone(), g.avatar_url.clone()))
            .collect();

        if dms.is_empty() && servers.is_empty() {
            return self.forward_empty().into_any_element();
        }

        let mut root = div().flex().flex_col();

        if !dms.is_empty() {
            let mut section = div().flex().flex_col();
            section = section
                .child(self.forward_section(SharedString::from(crate::i18n::tr("chat.forwardDirectMessages"))));
            for (channel_id, name, avatar, is_group) in dms {
                let face = self.avatar(avatar.as_deref(), &name, 32.0, 12.0, cx);
                let leading = div()
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_2()
                    .border_color(Theme::border_default())
                    .rounded_full()
                    .child(div().size(px(28.0)).overflow_hidden().rounded_full().child(face))
                    .into_any_element();
                let group_icon = is_group.then(|| {
                    div()
                        .flex_none()
                        .child(icon("icons/solar-users-group-rounded-bold-duotone.svg", 14.0, Theme::text_muted()))
                        .into_any_element()
                });
                let target = Target::Dm { channel_id: channel_id.clone() };
                let row = self.forward_row(
                    SharedString::from(format!("forward-dm-{channel_id}")),
                    target.key(),
                    leading,
                    name,
                    group_icon,
                    target,
                    cx,
                );
                section = section.child(row);
            }
            root = root.child(section);
        }

        if !servers.is_empty() {
            let this = cx.entity();
            let mut section = div().flex().flex_col();
            section =
                section.child(self.forward_section(SharedString::from(crate::i18n::tr("chat.forwardServers"))));
            for (guild_id, name, avatar) in servers {
                let face = self.avatar_shaped(avatar.as_deref(), &name, 28.0, 12.0, Some(8.0), cx);
                let loading = self.forward.as_ref().and_then(|s| s.loading.clone());
                let disabled = loading.is_some();
                let group = SharedString::from(format!("forward-srv-{guild_id}-grp"));
                let this = this.clone();
                let open_gid = guild_id.clone();
                let row = div()
                    .id(SharedString::from(format!("forward-srv-{guild_id}")))
                    .group(group.clone())
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(12.0))
                    .when(!disabled, |d| d.cursor_pointer().hover(|s| s.bg(Theme::interactive_muted())))
                    .child(
                        div()
                            .size(px(32.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .border_2()
                            .border_color(Theme::border_default())
                            .rounded(px(10.0))
                            .child(div().size(px(28.0)).overflow_hidden().rounded(px(8.0)).child(face)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(14.0))
                            .line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(name)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .opacity(0.6)
                            .group_hover(group.clone(), |s| s.opacity(1.0))
                            .child(icon("icons/lucide-chevron-right.svg", 16.0, Theme::text_muted())),
                    )
                    .when(!disabled, |d| {
                        d.on_click(move |_, _, cx| {
                            let gid = open_gid.clone();
                            this.update(cx, |view, cx| view.forward_open_guild(gid, cx));
                        })
                    });
                section = section.child(row);
            }
            root = root.child(section);
        }

        root.into_any_element()
    }

    /// Channel list body: the selected guild's writable channels, grouped by category, filtered by
    /// the query. Excludes voice/stage channels and the source channel itself (React's filter).
    fn forward_channel_body(&mut self, guild_id: &str, query: &str, cx: &mut Context<Self>) -> AnyElement {
        let source_channel = self.forward.as_ref().map(|s| s.source_channel_id.clone()).unwrap_or_default();
        let source_guild = self.forward.as_ref().map(|s| s.source_guild_id.clone()).unwrap_or_default();
        let needs_sticker_permission = self.forward.as_ref().is_some_and(|s| s.has_stickers)
            && !self.guild_permission(guild_id, crate::permissions::ADMINISTRATOR);
        let needs_external = needs_sticker_permission && self.forward.as_ref().is_some_and(|s| s.sticker_sources.iter().any(|source|source != guild_id));
        let categories = self.known_channels(guild_id).unwrap_or_default();

        // Build (category_name, Vec<(channel_id, name)>) preserving category order, keeping only
        // writable text channels that pass the query.
        let mut groups: Vec<(String, Vec<(String, String, &'static str)>)> = Vec::new();
        for category in &categories {
            let mut rows = Vec::new();
            for channel in &category.channels {
                // Drop the source channel itself, and voice/stage channels.
                if guild_id == source_guild && channel.id == source_channel {
                    continue;
                }
                if channel.channel_type == "voice" || channel.channel_type == "stage" {
                    continue;
                }
                if self.forward.as_ref().is_some_and(|state| state.tuval.is_some()) && !self.tuval_target_allowed(guild_id, channel) {
                    continue;
                }
                if needs_external && !crate::chat::message_policy::channel_has_permission(channel.effective_permissions, crate::permissions::USE_EXTERNAL_STICKERS) { continue; }
                if needs_sticker_permission && !crate::chat::message_policy::channel_has_permission(
                    channel.effective_permissions, crate::permissions::SEND_STICKERS,
                ) {
                    continue;
                }
                if !query.is_empty() && !channel.name.to_lowercase().contains(query) {
                    continue;
                }
                rows.push((channel.id.clone(), channel.name.clone(), crate::server::channel_icon(channel)));
            }
            if rows.is_empty() {
                continue;
            }
            let cat_name = if category.category_name.is_empty() {
                crate::i18n::tr("chat.forwardNoCategory").to_owned()
            } else {
                category.category_name.clone()
            };
            groups.push((cat_name, rows));
        }

        if groups.is_empty() {
            return self.forward_empty().into_any_element();
        }

        let gid = guild_id.to_owned();
        let mut root = div().flex().flex_col();
        for (cat_name, rows) in groups {
            let mut section = div().flex().flex_col();
            section = section.child(self.forward_section(SharedString::from(cat_name)));
            for (channel_id, name, kind_icon) in rows {
                let leading = div()
                    .size(px(32.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.0))
                    .bg(alpha(Theme::surface_inset(), 0.5))
                    .child(icon(kind_icon, 16.0, Theme::text_tertiary()))
                    .into_any_element();
                let target = Target::Channel { channel_id: channel_id.clone(), guild_id: gid.clone() };
                let row = self.forward_row(
                    SharedString::from(format!("forward-ch-{channel_id}")),
                    target.key(),
                    leading,
                    name,
                    None,
                    target,
                    cx,
                );
                section = section.child(row);
            }
            root = root.child(section);
        }

        root.into_any_element()
    }
}
