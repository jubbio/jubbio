//! The thread opens beside its channel, like the web's `ChatSidePanel`: the channel keeps its rows, scroll
//! position, composer and header, and nothing is fetched again when the thread closes.
//!
//! Every chat action reads the open channel from `HomeView`. Two chats are on screen here, so the state of the
//! one that is not in use is parked in the panel. Pressing or typing in a pane puts its state back first.
use super::*;
use crate::{
    home::{Fetch, Pagination},
    ui::{anchor, icon, tooltip::SimpleTooltip},
};
use gpui::{ListAlignment, ListState, MouseButton, ScrollHandle};
use std::time::{Duration, Instant};

/// A thread picked in the sidebar while another channel is open. Opening its channel can first need an entry
/// check, so the thread waits for the channel.
pub(in crate::chat::message_tools) struct Waiting {
    pub(super) scope: Scope,
    pub(super) data: ThreadMetadata,
    pub(super) jump: Option<(String, String)>,
    pub(super) until: Instant,
}

#[derive(Default)]
pub(super) struct Workspace {
    parked: Option<Box<Pane>>,
    motion: PanelTransition,
    preferred: Option<f32>,
    dragging: Option<(f32, f32)>,
}

const REVEAL: Duration = Duration::from_millis(180);
const EXIT: Duration = Duration::from_millis(150);
// A cold text layout or a slow GPU can take longer than the entire reveal.
// Advance only on rendered frames so the first expensive frame cannot skip it.
const MAX_FRAME_STEP: Duration = Duration::from_millis(45);

#[derive(Default)]
struct PanelTransition {
    last_frame: Option<Instant>,
    elapsed: Duration,
    exit_from: Option<f32>,
}

impl PanelTransition {
    fn open(&self) -> bool {
        self.exit_from.is_none() && self.elapsed >= REVEAL
    }

    fn advance(&mut self, now: Instant) -> f32 {
        if self.open() {
            return 1.;
        }
        if let Some(last) = self.last_frame.replace(now) {
            self.elapsed += now.saturating_duration_since(last).min(MAX_FRAME_STEP);
        } else if !crate::navigation::animations_enabled() {
            self.elapsed = REVEAL;
        }
        self.progress()
    }

    fn progress(&self) -> f32 {
        if let Some(from) = self.exit_from {
            let t = (self.elapsed.as_secs_f32() / EXIT.as_secs_f32()).min(1.);
            return from * (1. - t * t);
        }
        let t = (self.elapsed.as_secs_f32() / REVEAL.as_secs_f32()).min(1.);
        1. - (1. - t).powf(1.7)
    }

    fn dismiss(&mut self, now: Instant) {
        if self.exit_from.is_none() {
            self.exit_from = Some(self.progress());
            self.elapsed = Duration::ZERO;
            self.last_frame = Some(now);
        }
    }
}

/// Everything `HomeView` keeps for the one channel it treats as open.
struct Pane {
    channel: Option<String>,
    messages: Fetch<crate::chat::messages::ChatHistory>,
    scroll: ScrollHandle,
    list: ListState,
    pagination: Pagination,
    forum: Option<ForumState>,
    composer: Entity<TextInput>,
    draft_scope: Option<String>,
    reply: Option<crate::actions::Reply>,
    editing: Option<String>,
    typing_sent: Option<Instant>,
    voice: Option<crate::chat::voice_message::VoiceRec>,
    pins: crate::chat::pins::PinsState,
    timed: crate::chat::suggestions::Pins,
    autocomplete: crate::chat::autocomplete::State,
    command: crate::chat::slash::ParkedDraft,
    mention_here: bool,
    mention_everyone: bool,
    expiry: crate::chat::expiry::State,
    selection: crate::chat::bulk_delete::MessageSelection,
    compact_picker: bool,
    permissions: Option<(String, u64, bool)>,
    links: crate::chat::message_tools::thread_index::ThreadIndex,
    playing: Option<crate::chat::message_tools::media::Playing>,
    history: u64,
}

impl Pane {
    fn new(cx: &mut Context<HomeView>) -> Self {
        Self {
            channel: None,
            messages: Fetch::Loading,
            scroll: ScrollHandle::new(),
            list: ListState::new(0, ListAlignment::Bottom, px(0.)),
            pagination: Pagination::default(),
            forum: None,
            composer: HomeView::new_composer(cx),
            draft_scope: None,
            reply: None,
            editing: None,
            typing_sent: None,
            voice: None,
            pins: Default::default(),
            timed: Default::default(),
            autocomplete: Default::default(),
            command: Default::default(),
            mention_here: false,
            mention_everyone: false,
            expiry: Default::default(),
            selection: Default::default(),
            compact_picker: false,
            permissions: None,
            links: Default::default(),
            playing: None,
            history: 0,
        }
    }

    /// Exchanges this pane with the one `HomeView` holds. Drafts, sends and uploads are kept per channel and stay.
    fn swap(&mut self, view: &mut HomeView) {
        use std::mem::swap;
        let Some(server) = view.server.as_mut() else { return };
        swap(&mut self.channel, &mut server.channel);
        swap(&mut self.messages, &mut server.messages);
        swap(&mut self.scroll, &mut server.scroll);
        swap(&mut self.list, &mut server.messages_list);
        swap(&mut self.pagination, &mut server.pagination);
        swap(&mut self.forum, &mut server.forum);
        swap(&mut self.composer, &mut view.composer);
        swap(&mut self.draft_scope, &mut view.draft_scope);
        swap(&mut self.reply, &mut view.reply);
        swap(&mut self.editing, &mut view.editing);
        swap(&mut self.typing_sent, &mut view.last_typing_sent);
        swap(&mut self.voice, &mut view.voice_rec);
        swap(&mut self.pins, &mut view.message_pins);
        swap(&mut self.history, &mut view.realtime.history_epoch);
        let ui = &mut view.message_ui;
        swap(&mut self.timed, &mut ui.timed);
        swap(&mut self.autocomplete, &mut ui.autocomplete);
        ui.slash.swap_draft(&mut self.command);
        swap(&mut self.mention_here, &mut ui.composer_mention_here);
        swap(&mut self.mention_everyone, &mut ui.composer_mention_everyone);
        swap(&mut self.expiry, &mut ui.expiry);
        swap(&mut self.selection, &mut ui.bulk);
        swap(&mut self.compact_picker, &mut ui.compact_composer_picker);
        swap(&mut self.permissions, &mut ui.permission_cache);
        swap(&mut self.links, &mut ui.tools.thread_index);
        swap(&mut self.playing, &mut ui.tools.playing);
    }
}

fn open_channel(view: &HomeView) -> Option<&str> {
    view.server.as_ref()?.channel.as_deref()
}

impl HomeView {
    fn parked_pane(&self) -> Option<&Pane> {
        self.message_ui.tools.discussion.as_ref()?.workspace.parked.as_deref()
    }

    /// The player of the pane beside the one in use.
    pub(in crate::chat::message_tools) fn parked_audio(&mut self) -> Option<&mut Option<crate::chat::message_tools::media::Playing>> {
        let pane = self.message_ui.tools.discussion.as_mut()?.workspace.parked.as_deref_mut()?;
        Some(&mut pane.playing)
    }

    /// The channel of the pane that is on screen but not in use.
    pub(crate) fn parked_channel(&self) -> Option<&str> {
        self.server.as_ref()?;
        self.parked_pane()?.channel.as_deref()
    }

    pub(crate) fn parked_messages(&mut self, channel: &str) -> Option<&mut crate::chat::messages::ChatHistory> {
        if self.parked_channel() != Some(channel) {
            return None;
        }
        match &mut self.message_ui.tools.discussion.as_mut()?.workspace.parked.as_mut()?.messages {
            Fetch::Ready(rows) => Some(rows),
            _ => None,
        }
    }

    /// `(parent channel, thread channel)` while a message thread is open beside its channel.
    pub(crate) fn thread_split(&self) -> Option<(String, String)> {
        let panel = self.message_ui.tools.discussion.as_ref()?;
        let child = panel.channel()?;
        let parent = panel.scope.1.as_str();
        let (open, parked) = (open_channel(self)?, self.parked_channel()?);
        ((open, parked) == (parent, child) || (open, parked) == (child, parent))
            .then(|| (parent.to_owned(), child.to_owned()))
    }

    /// The channel the page belongs to. A thread beside it does not change the route, the sidebar or the member list.
    pub(crate) fn primary_channel(&self) -> Option<String> {
        self.thread_split().map(|(parent, _)| parent).or_else(|| open_channel(self).map(str::to_owned))
    }

    fn swap_panes(&mut self) {
        let Some(mut pane) = self.message_ui.tools.discussion.as_mut().and_then(|p| p.workspace.parked.take()) else {
            return;
        };
        pane.swap(self);
        if let Some(panel) = self.message_ui.tools.discussion.as_mut() {
            panel.workspace.parked = Some(pane);
        }
    }

    /// Runs `work` with the pane of `channel` open, then returns to the pane in use. `work` may close the thread
    /// or navigate away; the panes are left as it put them then.
    pub(crate) fn in_pane<R>(&mut self, channel: Option<&str>, work: impl FnOnce(&mut Self) -> R) -> R {
        if channel.is_none() || self.parked_channel() != channel {
            return work(self);
        }
        let home = open_channel(self).map(str::to_owned);
        self.swap_panes();
        let result = work(self);
        if open_channel(self) == channel && self.parked_channel() == home.as_deref() {
            self.swap_panes();
        }
        result
    }

    /// `in_pane` for drawing. The anchors of popovers follow the pane in use only.
    pub(crate) fn draw_pane<R>(&mut self, channel: Option<&str>, draw: impl FnOnce(&mut Self) -> R) -> R {
        let parked = channel.is_some() && self.parked_channel() == channel;
        let before = anchor::mute(parked);
        let result = self.in_pane(channel, |view| {
            if parked {
                view.cache_message_permissions();
            }
            draw(view)
        });
        anchor::mute(before);
        result
    }

    /// Makes the pane of `channel` the one that shortcuts, menus and the composer act on.
    pub(crate) fn activate_pane(&mut self, channel: &str, cx: &mut Context<Self>) -> bool {
        if self.parked_channel() != Some(channel) {
            return open_channel(self) == Some(channel);
        }
        self.swap_panes();
        self.message_ui.emoji_picker = None;
        self.cache_message_permissions();
        cx.notify();
        true
    }

    /// The pane whose composer is `input`. False for the composer of a thread that is no longer open.
    pub(crate) fn activate_composer(&mut self, input: &Entity<TextInput>, cx: &mut Context<Self>) -> bool {
        if self.composer == *input {
            return true;
        }
        let Some(channel) = self.parked_pane().filter(|pane| pane.composer == *input).and_then(|pane| pane.channel.clone())
        else {
            return false;
        };
        self.activate_pane(&channel, cx)
    }

    /// The keyboard can reach the other composer without a press.
    pub(crate) fn activate_focused_composer(&mut self, window: &gpui::Window, cx: &mut Context<Self>) {
        let focused = self.parked_pane().map(|pane| pane.composer.clone()).filter(|input| input.read(cx).is_focused(window));
        if let Some(input) = focused {
            self.activate_composer(&input, cx);
        }
    }

    /// Parks the channel and leaves an empty pane open for the thread `child`.
    pub(super) fn park_channel(&mut self, child: String, cx: &mut Context<Self>) {
        let mut pane = Box::new(Pane::new(cx));
        pane.swap(self);
        if let Some(state) = self.server.as_mut() {
            state.channel = Some(child);
        }
        self.message_ui.emoji_picker = None;
        self.reaction_hover.dismiss();
        if let Some(panel) = self.message_ui.tools.discussion.as_mut() {
            panel.workspace.parked = Some(pane);
        }
    }

    /// Drops the thread and brings its channel back as it was. False when no thread is open.
    pub(crate) fn close_thread_pane(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((parent, child)) = self.thread_split() else {
            return false;
        };
        self.activate_pane(&parent, cx);
        let panel = self.message_ui.tools.discussion.take();
        if panel.and_then(|panel| panel.workspace.parked).is_some_and(|thread| thread.playing.is_some()) {
            crate::video::audio::close();
        }
        self.stores.clear_new_message_marker(&child);
        self.message_ui.emoji_picker = None;
        self.reaction_hover.dismiss();
        self.sync_gateway_subscriptions();
        cx.notify();
        true
    }

    /// The forum state that carries the open thread's post, in whichever pane it is.
    pub(super) fn thread_forum(&self) -> Option<&ForumState> {
        let child = self.message_ui.tools.discussion.as_ref()?.channel()?;
        if open_channel(self) == Some(child) {
            return self.server.as_ref()?.forum.as_ref();
        }
        self.parked_pane().filter(|pane| pane.channel.as_deref() == Some(child))?.forum.as_ref()
    }

    pub(super) fn thread_forum_mut(&mut self) -> Option<&mut ForumState> {
        let child = self.message_ui.tools.discussion.as_ref()?.channel()?.to_owned();
        if open_channel(self) == Some(child.as_str()) {
            return self.server.as_mut()?.forum.as_mut();
        }
        let pane = self.message_ui.tools.discussion.as_mut()?.workspace.parked.as_mut()?;
        pane.forum.as_mut().filter(|_| pane.channel.as_deref() == Some(child.as_str()))
    }

    /// The loaded rows of the channel the thread belongs to.
    pub(super) fn thread_parent_rows(&self) -> &[Message] {
        let Some(panel) = self.message_ui.tools.discussion.as_ref() else {
            return &[];
        };
        if open_channel(self) == Some(panel.scope.1.as_str()) {
            return self.open_rows().unwrap_or_default();
        }
        match self.parked_pane().map(|pane| (&pane.channel, &pane.messages)) {
            Some((Some(channel), Fetch::Ready(rows))) if *channel == panel.scope.1 => rows,
            _ => &[],
        }
    }

    /// Below two usable composer widths only the thread is shown.
    pub(crate) fn thread_covers_channel(&self) -> bool {
        self.thread_split().is_some() && self.thread_width().is_none()
            && self.message_ui.tools.discussion.as_ref().is_some_and(|panel| panel.workspace.motion.open())
    }

    fn thread_width(&self) -> Option<f32> {
        let space = &self.message_ui.tools.discussion.as_ref()?.workspace;
        layout::split_width(self.message_ui.tools.thread_area.get(), space.preferred.unwrap_or(layout::DEFAULT_WIDTH))
    }

    /// Measure the whole row while the channel is still on its own. Starting
    /// with zero here used to remove the channel for the first frame.
    pub(crate) fn thread_space_probe(&self, cx: &Context<Self>) -> AnyElement {
        let area = self.message_ui.tools.thread_area.clone();
        let open = self.thread_split().is_some();
        let weak = cx.weak_entity();
        gpui::canvas(
            move |bounds, _, cx| {
                let width = (f32::from(bounds.size.width) - 24.).max(0.);
                if (width - area.get()).abs() < 0.5 { return; }
                area.set(width);
                if open {
                    let weak = weak.clone();
                    cx.defer(move |cx| {
                        let _ = weak.update(cx, |view, cx| {
                            if let Some(panel) = view.message_ui.tools.discussion.as_mut() {
                                if layout::split_width(width, layout::DEFAULT_WIDTH).is_none() {
                                    panel.workspace.dragging = None;
                                }
                                cx.notify();
                            }
                        });
                    });
                }
            },
            |_, _, _, _| {},
        ).absolute().inset_0().into_any_element()
    }

    /// Animate only explicit dismissal. Permission changes, deleted sources
    /// and navigation must discard the old thread immediately.
    pub(super) fn dismiss_thread_panel(&mut self, cx: &mut Context<Self>) {
        let Some((parent, _)) = self.thread_split() else {
            self.return_to_thread_source(false, cx);
            return;
        };
        if !crate::navigation::animations_enabled() {
            self.close_thread_pane(cx);
            return;
        }
        self.activate_pane(&parent, cx);
        let Some(panel) = self.message_ui.tools.discussion.as_mut() else { return };
        let space = &mut panel.workspace;
        space.dragging = None;
        space.motion.dismiss(cx.background_executor().now());
        cx.notify();
    }

    pub(crate) fn thread_drag_finish(&mut self, cx: &mut Context<Self>) {
        if let Some(panel) = self.message_ui.tools.discussion.as_mut() {
            if panel.workspace.dragging.take().is_some() {
                cx.notify();
            }
        }
    }

    /// The thread with its resize handle, to the right of the channel.
    pub(crate) fn thread_side_panel(&mut self, window: &gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_, child) = self.thread_split()?;
        let space = &mut self.message_ui.tools.discussion.as_mut()?.workspace;
        let closing = space.motion.exit_from.is_some();
        let progress = space.motion.advance(cx.background_executor().now());
        if closing && progress <= 0. {
            self.close_thread_pane(cx);
            return None;
        }
        if closing || progress < 1. {
            window.request_animation_frame();
        }
        let detail = self.draw_pane(Some(&child), |view| {
            let post = view.server.as_ref()?.forum.as_ref()?.post.clone()?;
            Some(view.forum_detail(post, true, cx))
        })?;
        let width = self.thread_width();
        let space = &self.message_ui.tools.discussion.as_ref()?.workspace;
        let measured = self.message_ui.tools.thread_area.get();
        let dragging = space.dragging.is_some();
        let pressed = child.clone();
        let dropped = child.clone();
        let mut panel = div()
            .id("thread-workspace")
            .debug_selector(|| "thread-workspace".into())
            .relative()
            .h_full()
            .min_w_0()
            .flex()
            .capture_any_mouse_down(cx.listener(move |view, _, _, cx| {
                if !closing { view.activate_pane(&pressed, cx); }
            }))
            .on_drop(cx.listener(move |view, files: &gpui::ExternalPaths, _, cx| {
                if !closing { view.drop_in_pane(&dropped, files, cx); }
            }))
            .child(detail);
        if let Some(width) = width {
            let handle = div()
                .id("thread-resize")
                .debug_selector(|| "thread-resize".into())
                .group("thread-resize")
                .tab_index(0)
                .absolute()
                .left_0()
                .top(px(12.))
                .bottom(px(12.))
                .w(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .cursor(gpui::CursorStyle::ResizeLeftRight)
                .child(
                    div()
                        .absolute()
                        .left(px(5.))
                        .top_0()
                        .w(px(2.))
                        .h_full()
                        .rounded_full()
                        .when(dragging, |line| line.bg(Theme::accent_primary()))
                        .when(!dragging, |line| line.group_hover("thread-resize", |s| s.bg(Theme::interactive_active()))),
                )
                .child(
                    div()
                        .relative()
                        .w(px(12.))
                        .h(px(20.))
                        .flex()
                        .justify_center()
                        .items_center()
                        .rounded(px(3.))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(Theme::surface_overlay())
                        .child(icon("icons/lucide-grip-vertical.svg", 10., Theme::text_secondary())),
                )
                .simple_tooltip("thread-resize", tr("server.resizeChat"))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, event: &gpui::MouseDownEvent, _, cx| {
                        let Some(panel) = view.message_ui.tools.discussion.as_mut() else {
                            return;
                        };
                        if event.click_count == 2 {
                            panel.workspace.preferred = None;
                            panel.workspace.dragging = None;
                        } else {
                            panel.workspace.dragging = Some((f32::from(event.position.x), width));
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_key_down(cx.listener(move |view, event: &gpui::KeyDownEvent, _, cx| {
                    let Some(panel) = view.message_ui.tools.discussion.as_mut() else {
                        return;
                    };
                    let next = match event.keystroke.key.as_str() {
                        "left" => width + 20.,
                        "right" => width - 20.,
                        "home" | "enter" => layout::DEFAULT_WIDTH,
                        "end" => measured,
                        _ => return,
                    };
                    if let Some(next) = layout::split_width(measured, next) {
                        panel.workspace.preferred = Some(next);
                        cx.stop_propagation();
                        cx.notify();
                    }
                }));
            // The detail keeps 12px at its right edge, outside the width the web gives the panel.
            panel = panel.flex_none().w(px(width + 12.)).child(handle);
        } else {
            // On narrow windows fade above the channel during the transition.
            // A flex sibling would squeeze the old chat down to zero first.
            panel = panel.absolute().top_0().bottom_0().w_full().bg(Theme::surface_base()).occlude();
        }
        if closing {
            panel = panel.child(div().absolute().inset_0().occlude());
        }
        Some(panel.opacity(progress).left(px(20. * (1. - progress))).into_any_element())
    }

    /// Follows the pointer over the whole shared area while the handle is held.
    pub(crate) fn thread_resize_area(&self, area: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        let dragging = self.message_ui.tools.discussion.as_ref().is_some_and(|p| p.workspace.dragging.is_some());
        area.when(dragging, |el| el.cursor(gpui::CursorStyle::ResizeLeftRight))
            .child(crate::shell::resize_events(
                cx,
                |view| view.message_ui.tools.discussion.as_ref().is_some_and(|p| p.workspace.dragging.is_some()),
                |view, event, _, cx| {
                    let Some(panel) = view.message_ui.tools.discussion.as_mut() else { return };
                    let space = &mut panel.workspace;
                    if let Some((start, original)) = space.dragging {
                        let next = original + start - f32::from(event.position.x);
                        if let Some(width) = layout::split_width(view.message_ui.tools.thread_area.get(), next) {
                            space.preferred = Some(width);
                            cx.notify();
                        }
                    }
                },
                Self::thread_drag_finish,
            ))
    }

    /// Files land in the chat they were dropped on, not in the one used last.
    pub(crate) fn drop_in_pane(&mut self, channel: &str, files: &gpui::ExternalPaths, cx: &mut Context<Self>) {
        if self.activate_pane(channel, cx) && self.editing.is_none() && self.file_drop_denial().is_none() {
            self.add_composer_paths(channel.to_owned(), files.paths().to_vec(), cx);
        }
    }
}
