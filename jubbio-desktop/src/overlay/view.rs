//! What the overlay window draws (`overlay.html`, `overlay-passive.html`, `overlay-renderer.js`).
//!
//! Passive: the people of the voice channel, bottom left. Interactive (opened by the shortcut): a dimmed screen with the top
//! bar (logo, servers, clock, battery, chat widget menu), the draggable participants widget and chat widget marker, the
//! control bar and the source picker.
use super::positions::Point;
use super::prefs::ChatPrefs;
use super::runtime::Mode;
use crate::home::HomeView;
use crate::theme::{alpha, tw};
use crate::ui::{icon, Select, Slider};
use crate::voice::ui::{OverlaySource, OverlaySourceKind};
use gpui::{
    div, prelude::*, px, AnyElement, Context, Entity, FocusHandle, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Render,
    SharedString, Subscription, Window,
};
use std::time::Instant;

pub(super) const ACCENT: u32 = 0xadff08;
/// The height of the top bar: the chat widget menu hangs under it.
const BAR_H: f32 = 76.0;
const MUTED: u32 = 0xef4444;
const SPEAKING: u32 = ACCENT;
const DEAF_RED: u32 = 0xe74856;

pub(super) fn c(hex: u32) -> gpui::Rgba {
    gpui::rgb(hex)
}
pub(super) fn c_a(hex: u32, a: f32) -> gpui::Rgba {
    alpha(gpui::rgb(hex), a)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Applications,
    Screens,
    Camera,
}

struct Modal {
    tab: Tab,
    selected: Option<String>,
    /// `modalShareAudio`: the desktop sound goes with a screen share.
    audio: bool,
}

pub struct OverlayView {
    pub(super) home: Entity<HomeView>,
    focus: FocusHandle,
    /// The widget being dragged: the pointer's offset inside it.
    drag: Option<(f32, f32)>,
    moved: Option<Point>,
    chat_drag: Option<(f32, f32)>,
    chat_moved: Option<Point>,
    /// The server card: the pointer's offset inside it while it is dragged, and where it was left.
    pub(super) card_drag: Option<(f32, f32)>,
    pub(super) card_moved: Option<Point>,
    /// The chat widget menu and its unsaved copy (the stored one lives in the preferences).
    chat_open: bool,
    chat: ChatPrefs,
    modal: Option<Modal>,
    /// The folders open in the server bar (`expandedFolders`).
    open_folders: std::collections::HashSet<String>,
    since: Option<Instant>,
    _watch: Subscription,
    _escape: Subscription,
}

fn tr(key: &'static str) -> SharedString {
    SharedString::from(crate::i18n::tr(key))
}

impl OverlayView {
    pub fn new(home: Entity<HomeView>, cx: &mut Context<Self>) -> Self {
        let watch = cx.observe(&home, |_, _, cx| cx.notify());
        let composer = home.read(cx).composer.clone();
        let escape = cx.subscribe(&composer, |this, _, _: &crate::input::Cancel, cx| {
            this.home.update(cx, |home, hcx| home.overlay_card_close(hcx));
        });
        let chat = home.read(cx).overlay.prefs.chat.clone();
        Self {
            home,
            focus: cx.focus_handle(),
            drag: None,
            moved: None,
            chat_drag: None,
            chat_moved: None,
            card_drag: None,
            card_moved: None,
            chat_open: false,
            chat,
            modal: None,
            open_folders: Default::default(),
            since: None,
            _watch: watch,
            _escape: escape,
        }
    }

    fn close_chat_menu(&mut self, cx: &mut Context<Self>) {
        // closing without Save throws the changes away
        self.chat = self.home.read(cx).overlay.prefs.chat.clone();
        self.chat_open = false;
    }

    // ---- passive ------------------------------------------------------------------------------------------------------

    fn pill(name: AnyElement, avatar: AnyElement, speaking: bool, muted: bool, deafened: bool) -> AnyElement {
        let ring = if speaking { Some(SPEAKING) } else if muted || deafened { Some(MUTED) } else { None };
        let opacity = if speaking { 1.0 } else if deafened { 0.25 } else if muted { 0.35 } else { 0.4 };
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .opacity(opacity)
            .child(div().size(px(32.0)).flex_none().rounded_full().border_2().border_color(ring.map(c).unwrap_or_else(|| gpui::rgba(0))).overflow_hidden().child(avatar))
            .child(
                div()
                    .max_w(px(140.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(13.0))
                    .line_height(px(18.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(c(0xe4e4e7))
                    .child(name),
            )
            .into_any_element()
    }

    // ---- interactive pieces --------------------------------------------------------------------------------------------

    /// The picture of a server, or its initials on slate when it has none (renderGuildIcon).
    fn guild_tile(home: &Entity<HomeView>, url: Option<&str>, name: &str, size: f32, radius: f32, cx: &mut Context<Self>) -> AnyElement {
        // the picture once it has loaded; until then (and when it never does) the initials on slate
        if let Some(url) = url {
            let picture = home.update(cx, |home, hcx| home.images.get_playing(url, size as u32, false, hcx));
            if let Some(picture) = picture {
                return crate::media::picture(picture, format!("overlay-tile-{url}-{size}")).size(px(size)).flex_none().object_fit(gpui::ObjectFit::Cover).rounded(px(radius)).into_any_element();
            }
        }
        let initials: String = name.split_whitespace().filter_map(|word| word.chars().next()).take(2).collect();
        div()
            .size(px(size))
            .flex_none()
            .rounded(px(radius))
            .bg(c(0x27272a))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(size * 0.3))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(tw::white())
            .child(SharedString::from(if initials.is_empty() { "?".to_owned() } else { initials.to_uppercase() }))
            .into_any_element()
    }

    fn divider(height: f32, margin: f32) -> AnyElement {
        div().w(px(1.0)).h(px(height)).mx(px(margin)).bg(c_a(0x3f3f46, 0.6)).into_any_element()
    }

    fn top_bar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let home = self.home.clone();
        let rows = home.read(cx).rail_rows_with(&self.open_folders);
        let group_element = |color: gpui::Rgba, kids: Vec<AnyElement>| -> AnyElement {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(2.0))
                .px(px(4.0))
                .py(px(3.0))
                .rounded(px(18.0))
                .bg(alpha(color, 0.08))
                .border_1()
                .border_color(alpha(color, 0.19))
                .children(kids)
                .into_any_element()
        };
        let open_guild = home.read(cx).overlay.card.clone();
        let mut items: Vec<AnyElement> = Vec::new();
        let mut group: Option<(gpui::Rgba, Vec<AnyElement>)> = None;
        let mut has_servers = false;
        for row in rows {
            let tinted = matches!(&row, crate::rail::Row::Server { tint: Some(_), .. });
            if !tinted {
                if let Some((color, kids)) = group.take() {
                    items.push(group_element(color, kids));
                }
            }
            match row {
                crate::rail::Row::Home { .. } => {}
                crate::rail::Row::Server { index, name, avatar: url, .. } => {
                    has_servers = true;
                    let avatar = Self::guild_tile(&home, url.as_deref(), &name, 46.0, 13.0, cx);
                    let open = open_guild.is_some() && home.read(cx).data().and_then(|data| data.guilds.get(index)).map(|guild| &guild.id) == open_guild.as_ref();
                    // the server whose card is open wears a ring
                    let tile = div()
                        .id(SharedString::from(format!("overlay-guild-{index}")))
                        .flex_none()
                        .p(px(1.5))
                        .rounded(px(16.0))
                        .border_2()
                        .border_color(if open { c(ACCENT) } else { gpui::rgba(0) })
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.85))
                        .child(div().size(px(46.0)).rounded(px(13.0)).overflow_hidden().child(avatar))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.home.update(cx, |home, hcx| {
                                if open {
                                    home.overlay_card_close(hcx);
                                } else {
                                    home.overlay_card_open(index, hcx);
                                }
                            });
                            cx.notify();
                        }))
                        .into_any_element();
                    match group.as_mut() {
                        Some((_, kids)) if tinted => kids.push(tile),
                        _ => items.push(tile),
                    }
                }
                crate::rail::Row::Folder { id, color, expanded, previews, .. } => {
                    has_servers = true;
                    let mut grid = div().size_full().p(px(4.0)).flex().flex_wrap().gap(px(2.0));
                    for (url, name) in previews.into_iter().take(4) {
                        grid = grid.child(div().size(px(19.0)).rounded(px(4.0)).overflow_hidden().child(Self::guild_tile(&home, url.as_deref(), &name, 19.0, 4.0, cx)));
                    }
                    let toggle = id.clone();
                    let tile = div()
                        .id(SharedString::from(format!("overlay-folder-{id}")))
                        .flex_none()
                        .size(px(54.0))
                        .rounded(px(16.0))
                        .border_1()
                        .border_color(alpha(color, 0.5))
                        .bg(alpha(color, if expanded { 0.35 } else { 0.25 }))
                        .overflow_hidden()
                        .cursor_pointer()
                        .child(grid)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.open_folders.remove(&toggle) {
                                this.open_folders.insert(toggle.clone());
                            }
                            cx.notify();
                        }))
                        .into_any_element();
                    if expanded {
                        group = Some((color, vec![tile]));
                    } else {
                        items.push(tile);
                    }
                }
            }
        }
        if let Some((color, kids)) = group.take() {
            items.push(group_element(color, kids));
        }
        let servers = div().id("overlay-servers").flex().items_center().gap(px(2.0)).max_w(px(900.0)).overflow_x_scroll().children(items);

        let clock = chrono::Local::now().format("%H:%M").to_string();
        let battery = super::battery();
        let chat_on = self.chat.enabled;
        let mut bar = div()
            .flex()
            .items_center()
            .h(px(BAR_H))
            .px(px(18.0))
            .rounded(px(20.0))
            .border_1()
            .border_color(c_a(0x3f3f46, 0.6))
            .bg(c_a(0x141416, 0.96))
            .shadow_lg()
            .child(gpui::img("icons/jubbio-logo.svg").size(px(24.0)).flex_none());
        if has_servers {
            bar = bar.child(Self::divider(28.0, 14.0)).child(servers);
        }
        bar = bar
            .child(Self::divider(28.0, 14.0))
            .child(div().text_size(px(13.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(c(0xe4e4e7)).child(SharedString::from(clock)));
        if let Some((percent, charging)) = battery {
            let fill = if percent <= 15 { 0xf87171 } else if percent <= 35 { 0xfacc15 } else { ACCENT };
            bar = bar.child(Self::divider(14.0, 8.0)).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .w(px(20.0))
                                    .h(px(10.0))
                                    .p(px(1.0))
                                    .rounded(px(2.0))
                                    .border_1()
                                    .border_color(c_a(0x71717a, 0.8))
                                    .child(div().h_full().w(px(16.0 * f32::from(percent) / 100.0)).rounded(px(1.0)).bg(c(fill))),
                            )
                            .child(div().w(px(2.0)).h(px(4.0)).bg(c_a(0x71717a, 0.8))),
                    )
                    .child(div().text_size(px(10.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(c(0xa1a1aa)).child(SharedString::from(format!("{percent}%"))))
                    .when(charging, |d| d.child(icon("icons/solar-bolt-bold-duotone.svg", 10.0, c(ACCENT)))),
            );
        }
        bar = bar.child(Self::divider(14.0, 8.0)).child(
            div()
                .relative()
                .child(
                    div()
                        .id("overlay-chat-button")
                        .size(px(28.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(alpha(tw::white(), 0.1)))
                        .child(icon("icons/solar-chat-square-bold-duotone.svg", 16.0, if chat_on { c(ACCENT) } else { c(0xd4d4d8) }))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.chat_open {
                                this.close_chat_menu(cx);
                            } else {
                                this.chat_open = true;
                            }
                            cx.notify();
                        })),
                )
                .when(self.chat_open, |d| d.child(self.chat_menu(cx))),
        );
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .pt(px(20.0))
            .flex()
            .justify_center()
            .child(bar.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()))
            .into_any_element()
    }

    /// `#chat-dropdown`: the toggle, the server and channel, the size and Cancel / Save while something changed.
    fn chat_menu(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let stored = self.home.read(cx).overlay.prefs.chat.clone();
        let dirty = self.chat != stored;
        let enabled = self.chat.enabled;
        let guilds: Vec<(String, String)> = self.home.read(cx).data().map(|data| data.guilds.iter().map(|g| (g.id.clone(), g.name.clone())).collect()).unwrap_or_default();
        let channels = self.chat.guild_id.as_deref().map(|guild| self.home.read(cx).overlay_channels(guild)).unwrap_or_default();

        let switch = div()
            .id("overlay-chat-toggle")
            .w(px(36.0))
            .h(px(20.0))
            .p(px(2.0))
            .rounded(px(10.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .bg(if enabled { c(ACCENT) } else { c(0x3f3f46) })
            .when(enabled, |d| d.justify_end())
            .child(div().size(px(16.0)).rounded_full().bg(tw::white()))
            .on_click(cx.listener(|this, _, _, cx| {
                this.chat.enabled = !this.chat.enabled;
                cx.notify();
            }));

        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .size(px(32.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(10.0))
                            .bg(c_a(ACCENT, 0.14))
                            .child(icon("icons/solar-chat-square-bold-duotone.svg", 16.0, c(ACCENT))),
                    )
                    .child(div().flex_1().min_w_0().text_size(px(14.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(c(0xfafafa)).child(tr("overlay.chatWidget")))
                    .child(switch),
            );
        if enabled {
            let mut server = Select::new("overlay-menu-guild", self.chat.guild_id.clone().map(SharedString::from)).full_width().small().placeholder(tr("overlay.selectServer"));
            for (id, name) in guilds {
                server = server.option(SharedString::from(id), SharedString::from(name));
            }
            let server = server.on_change(cx.listener(|this, value: &SharedString, _, cx| {
                this.chat.guild_id = (!value.is_empty()).then(|| value.to_string());
                this.chat.channel_id = None;
                this.chat.channel_name = None;
                cx.notify();
            }));
            body = body.child(server);
            if self.chat.guild_id.is_some() {
                let mut channel = Select::new("overlay-menu-channel", self.chat.channel_id.clone().map(SharedString::from)).full_width().small().placeholder(tr("overlay.selectChannel"));
                for (id, name) in &channels {
                    channel = channel.option(SharedString::from(id.clone()), SharedString::from(name.clone()));
                }
                let channel = channel.on_change(cx.listener(move |this, value: &SharedString, _, cx| {
                    let id = value.to_string();
                    this.chat.channel_name = channels.iter().find(|(candidate, _)| *candidate == id).map(|(_, name)| name.clone());
                    this.chat.channel_id = (!id.is_empty()).then_some(id);
                    cx.notify();
                }));
                body = body.child(channel);
            }
            let size = |id: &'static str, caption: &'static str, value: f64, min: f32, max: f32, width: bool, cx: &mut Context<Self>| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_size(px(11.0))
                            .child(div().text_color(c(0xa1a1aa)).child(tr(caption)))
                            .child(div().text_color(c(0xd4d4d8)).child(SharedString::from(format!("{}px", value.round() as i64)))),
                    )
                    .child(Slider::new(id, value as f32).range(min, max).step(1.0).on_change(cx.listener(move |this, v: &f32, _, cx| {
                        let v = f64::from(*v).round();
                        if width {
                            this.chat.width = v
                        } else {
                            this.chat.height = v
                        }
                        cx.notify();
                    })))
            };
            body = body
                .child(div().text_size(px(11.0)).line_height(px(16.0)).text_color(c(0x71717a)).child(crate::i18n::tr("overlay.channelHint")))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .p(px(12.0))
                        .rounded(px(12.0))
                        .bg(c_a(0x0a0a0c, 0.6))
                        .border_1()
                        .border_color(c_a(0x27272a, 0.9))
                        .child(size("overlay-menu-width", "overlay.width", self.chat.width, 200.0, 500.0, true, cx))
                        .child(size("overlay-menu-height", "overlay.height", self.chat.height, 150.0, 600.0, false, cx)),
                );
        }
        if dirty {
            let button = |id: &'static str, label: SharedString, primary: bool| {
                div()
                    .id(id)
                    .px(px(14.0))
                    .py(px(7.0))
                    .rounded(px(9.0))
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(if primary { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }))
                    .when(primary, |d| d.bg(c(ACCENT)).text_color(tw::black()))
                    .when(!primary, |d| d.bg(c(0x27272a)).text_color(c(0xa1a1aa)).hover(|s| s.bg(c(0x3f3f46))))
                    .child(label)
            };
            body = body.child(
                div()
                    .pt(px(12.0))
                    .border_t_1()
                    .border_color(c_a(0x27272a, 0.9))
                    .flex()
                    .justify_end()
                    .gap(px(8.0))
                    .child(button("overlay-chat-cancel", tr("common.cancel"), false).on_click(cx.listener(|this, _, _, cx| {
                        this.close_chat_menu(cx);
                        cx.notify();
                    })))
                    .child(button("overlay-chat-save", tr("common.save"), true).on_click(cx.listener(|this, _, _, cx| {
                        let chat = this.chat.clone();
                        this.chat_open = false;
                        this.home.update(cx, |home, hcx| home.overlay_chat_save(chat, hcx));
                        cx.notify();
                    }))),
            );
        }
        div()
            .absolute()
            // under the bar (the button sits in the middle of it) and flush with its right edge
            .top(px(28.0 + (BAR_H - 28.0) / 2.0 + 10.0))
            .right(px(-18.0))
            .w(px(320.0))
            .p(px(16.0))
            .rounded(px(18.0))
            .border_1()
            .border_color(c_a(0x3f3f46, 0.6))
            .bg(c_a(0x141416, 0.98))
            .shadow_2xl()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(body)
            .into_any_element()
    }

    /// The row of the participants widget: avatar, name, state icons.
    fn row(avatar: AnyElement, name: AnyElement, speaking: bool, person: &crate::voice::VoiceParticipant) -> AnyElement {
        // status keys: small rounded chips, red for mute / deafen, yellow for the camera, a red "CANLI" pill for a stream
        let chip = |glyph: &'static str, color: gpui::Rgba, fill: gpui::Rgba| {
            div().size(px(24.0)).flex_none().flex().items_center().justify_center().rounded(px(8.0)).bg(fill).child(icon(glyph, 14.0, color))
        };
        let mut icons = div().flex().items_center().gap(px(4.0));
        if person.self_deaf {
            icons = icons.child(chip("icons/jubbio-headphone-off.svg", c(DEAF_RED), c_a(DEAF_RED, 0.15)));
        } else if person.self_mute {
            icons = icons.child(chip("icons/jubbio-microphone-off.svg", c(DEAF_RED), c_a(DEAF_RED, 0.15)));
        }
        if person.video {
            icons = icons.child(chip("icons/solar-camera-bold-duotone.svg", c(0xfacc15), c_a(0xeab308, 0.15)));
        }
        if person.streaming {
            icons = icons.child(
                div()
                    .h(px(20.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .rounded_full()
                    .bg(c(0xef4444))
                    .text_size(px(9.0))
                    .font(crate::theme::inter(FontWeight::BOLD))
                    .text_color(tw::white())
                    .child(div().size(px(5.0)).rounded_full().bg(tw::white()))
                    .child(crate::i18n::tr("server.live")),
            );
        }
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(8.0))
            .py(px(6.0))
            .rounded(px(12.0))
            // the one who speaks is lit: a wash of the accent behind the row and the full opacity
            .when(speaking, |d| d.bg(c_a(ACCENT, 0.10)))
            .when(!speaking, |d| d.opacity(0.65).hover(|s| s.opacity(1.0).bg(alpha(tw::white(), 0.06))))
            .child(
                div()
                    .size(px(36.0))
                    .flex_none()
                    .rounded_full()
                    .border_2()
                    .border_color(if speaking { c(ACCENT) } else { alpha(tw::white(), 0.10) })
                    .bg(c(0x27272a))
                    .overflow_hidden()
                    .child(avatar),
            )
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().text_size(px(14.0)).line_height(px(20.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(c(0xfafafa)).child(name))
            .child(icons)
            .into_any_element()
    }

    /// `#control-bar`: the room's own control bar (`voice/panel.rs::voice_control_bar`) in the overlay: the same 40px keys on
    /// the inset fill with their hairline, the corner chevrons, the 80px red leave key and the group's frame; only what the
    /// overlay can do is in it (no sounds, view menu or watch-together), and a round close key ends the row.
    fn control_bar(&mut self, connected: bool, _self_mute: bool, camera: bool, screen: bool, cx: &mut Context<Self>) -> AnyElement {
        use crate::theme::darker;
        use super::dark::Theme;
        let (muted, ptt, ptt_active) = {
            let home = self.home.read(cx);
            (
                home.voice.self_mute || home.voice.self_deaf,
                home.voice.ptt_mode(),
                home.voice.ptt_active,
            )
        };
        // size-10 button on `surface-inset` (25 % darker), 1px border
        let button = |id: &'static str| {
            div()
                .id(id)
                .size(px(40.0))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.0))
                .cursor_pointer()
                .border_1()
                .border_color(darker(Theme::border_strong(), 0.10))
                .bg(darker(Theme::surface_inset(), 0.25))
                .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.6)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        };
        let chevron = |id: &'static str| {
            div()
                .id(id)
                .absolute()
                .top(px(-2.0))
                .right(px(-2.0))
                .size(px(18.0))
                .rounded_full()
                .border_1()
                .border_color(darker(Theme::border_strong(), 0.10))
                .bg(Theme::surface_raised())
                .shadow_md()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                // the key sits on top of its button: it must not click the button underneath
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(icon("icons/lucide-chevron-down.svg", 12.0, Theme::text_secondary()))
        };
        let mic = {
            let (bg, border, color) = if ptt && ptt_active {
                (Some(Theme::accent_subtle()), alpha(Theme::accent_primary(), 0.5), Theme::accent_primary_text())
            } else if muted {
                (Some(alpha(tw::red_500(), 0.2)), alpha(tw::red_500(), 0.2), tw::red_400())
            } else {
                (None, alpha(Theme::border_strong(), 0.9), Theme::text_secondary())
            };
            let mut mic = button("overlay-mic").child(icon(
                if muted { "icons/jubbio-microphone-bold-muted-26.svg" } else { "icons/solar-microphone-bold.svg" },
                26.0,
                color,
            ));
            if let Some(bg) = bg {
                mic = mic.bg(bg).border_color(border);
            }
            mic.when(ptt, |d| d.opacity(if ptt_active { 1.0 } else { 0.5 }))
                .when(!ptt, |d| d.on_click(cx.listener(|this, _, _, cx| this.home.update(cx, |home, hcx| home.toggle_self_mute(hcx)))))
        };
        let mic_group = div().relative().flex().child(mic).child(chevron("overlay-mic-settings").on_click(cx.listener(|this, _, _, cx| {
            this.home.update(cx, |home, hcx| {
                home.open_settings(hcx);
                home.settings_select_tab(crate::user_settings::Tab::Voice, hcx);
                home.overlay_leave_to_main(hcx);
            });
        })));
        let camera_button = {
            let mut b = button("overlay-camera").child(icon(
                "icons/solar-webcam-bold.svg",
                26.0,
                if camera { tw::yellow_400() } else { Theme::text_secondary() },
            ));
            if camera {
                b = b.bg(alpha(tw::yellow_500(), 0.2)).border_color(alpha(tw::yellow_500(), 0.2));
            }
            b.on_click(cx.listener(move |this, _, _, cx| {
                if camera {
                    this.home.update(cx, |home, hcx| home.toggle_voice_video(false, hcx));
                } else {
                    this.open_modal(Tab::Camera, cx);
                }
            }))
        };
        let camera_group = div().relative().flex().child(camera_button).when(camera, |d| {
            d.child(chevron("overlay-camera-settings").on_click(cx.listener(|this, _, _, cx| {
                this.home.update(cx, |home, hcx| {
                    home.start_voice_quality(false, hcx);
                    home.overlay_leave_to_main(hcx);
                });
            })))
        });
        let screen_button = {
            let mut b = button("overlay-screen").child(icon(
                "icons/solar-screencast-bold.svg",
                24.0,
                if screen { tw::green_400() } else { Theme::text_secondary() },
            ));
            if screen {
                b = b.bg(alpha(tw::green_500(), 0.2)).border_color(alpha(tw::green_500(), 0.2));
            }
            b.on_click(cx.listener(move |this, _, _, cx| {
                if screen {
                    this.home.update(cx, |home, hcx| home.toggle_voice_video(true, hcx));
                } else {
                    this.open_modal(Tab::Applications, cx);
                }
            }))
        };
        let screen_group = div().relative().flex().child(screen_button).when(screen, |d| {
            d.child(chevron("overlay-screen-settings").on_click(cx.listener(|this, _, _, cx| {
                this.home.update(cx, |home, hcx| {
                    home.start_voice_quality(true, hcx);
                    home.overlay_leave_to_main(hcx);
                });
            })))
        });
        let leave = div()
            .id("overlay-leave")
            .h(px(40.0))
            .w(px(80.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .cursor_pointer()
            .bg(tw::red_500())
            .hover(|s| s.bg(tw::red_600()))
            .child(icon("icons/solar-call-cancel-bold.svg", 24.0, tw::white()))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| this.home.update(cx, |home, hcx| home.leave_voice(hcx))));
        let close = button("overlay-close")
            .rounded_full()
            .child(icon("icons/lucide-x.svg", 20.0, Theme::text_secondary()))
            .on_click(cx.listener(|this, _, _, cx| this.home.update(cx, |home, hcx| home.overlay_close(hcx))));
        let divider = || div().w(px(1.0)).h(px(28.0)).mx(px(2.0)).flex_none().bg(Theme::border_strong());
        div()
            .absolute()
            .bottom(px(56.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .p(px(6.0))
                    .rounded(px(if connected { 16.0 } else { 28.0 }))
                    .border_1()
                    .border_color(alpha(Theme::surface_inset(), 0.5))
                    .bg(darker(Theme::surface_overlay(), 0.10))
                    .shadow_lg()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when(connected, |bar| bar.child(mic_group).child(camera_group).child(screen_group).child(divider()).child(leave))
                    // in a room the bar has no close key (Esc or a click on the empty screen closes the overlay); alone it is the only key
                    .when(!connected, |bar| bar.child(close)),
            )
            .into_any_element()
    }

    fn open_modal(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.modal = Some(Modal { tab, selected: None, audio: true });
        self.home.update(cx, |home, hcx| home.overlay_open_sources(hcx));
        cx.notify();
    }

    /// `#source-modal`.
    fn source_modal(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (tab, selected, share_audio) = self.modal.as_ref().map(|modal| (modal.tab, modal.selected.clone(), modal.audio))?;
        let sources: Vec<OverlaySource> = self
            .home
            .read(cx)
            .overlay_sources()
            .into_iter()
            .filter(|source| match tab {
                Tab::Applications => source.kind == OverlaySourceKind::Application,
                Tab::Screens => source.kind == OverlaySourceKind::Screen,
                Tab::Camera => source.kind == OverlaySourceKind::Camera,
            })
            .collect();
        let tabs = [(Tab::Applications, "voice.screenShare.applications"), (Tab::Screens, "voice.screenShare.screens"), (Tab::Camera, "voice.screenShare.camera")];
        let mut strip = div().flex().gap(px(4.0)).px(px(12.0)).pt(px(12.0)).pb(px(8.0));
        for (kind, label) in tabs {
            let active = tab == kind;
            strip = strip.child(
                div()
                    .id(SharedString::from(format!("overlay-tab-{label}")))
                    .flex_1()
                    .py(px(8.0))
                    .rounded(px(6.0))
                    .flex()
                    .justify_center()
                    .cursor_pointer()
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .when(active, |d| d.bg(c(0x3f3f46)).text_color(tw::white()))
                    .when(!active, |d| d.text_color(c(0xa1a1aa)).hover(|s| s.bg(c(0x27272a))))
                    .child(tr(label))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let audio = this.modal.as_ref().is_none_or(|modal| modal.audio);
                        this.modal = Some(Modal { tab: kind, selected: None, audio });
                        cx.notify();
                    })),
            );
        }
        let mut grid = div().id("overlay-sources").max_h(px(340.0)).overflow_y_scroll().px(px(12.0)).pb(px(8.0));
        if sources.is_empty() {
            grid = grid.child(div().h(px(128.0)).flex().items_center().justify_center().text_size(px(12.0)).text_color(c(0x71717a)).child(tr(if tab == Tab::Camera {
                "voice.screenShare.noCamera"
            } else {
                "voice.screenShare.noSource"
            })));
        } else {
            let mut rows = div().flex().flex_wrap().gap(px(8.0));
            for source in sources {
                let on = selected.as_deref() == Some(source.key.as_str());
                let thumb = self.home.read(cx).voice.thumbs.get(&source.key).cloned();
                let key = source.key.clone();
                let tile = div()
                    .id(SharedString::from(format!("overlay-source-{}", source.key)))
                    .w(px(238.0))
                    .rounded(px(6.0))
                    .border_2()
                    .border_color(if on { c(ACCENT) } else { gpui::rgba(0) })
                    .overflow_hidden()
                    .cursor_pointer()
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .h(px(120.0))
                            .bg(c(0x0a0a0c))
                            .when_some(thumb, |d, picture| d.child(gpui::img(picture).size_full().object_fit(gpui::ObjectFit::Contain)))
                            .when(tab == Tab::Camera, |d| d.flex().items_center().justify_center().child(icon("icons/solar-camera-bold-duotone.svg", 28.0, c(0xa1a1aa))))
                            .child(
                                div()
                                    .absolute()
                                    .bottom_0()
                                    .left_0()
                                    .right_0()
                                    .p(px(6.0))
                                    .bg(c_a(0x000000, 0.6))
                                    .text_size(px(10.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(tw::white())
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .child(SharedString::from(source.name.clone())),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(modal) = this.modal.as_mut() {
                            modal.selected = Some(key.clone());
                        }
                        cx.notify();
                    }));
                rows = rows.child(tile);
            }
            grid = grid.child(rows);
        }
        let can_share = selected.is_some();
        let title = tr(if tab == Tab::Camera { "voice.screenShare.camera" } else { "voice.screenShare.title" });
        let panel = div()
            .w(px(520.0))
            .flex()
            .flex_col()
            .rounded(px(8.0))
            .border_1()
            .border_color(c(0x27272a))
            .bg(c(0x141416))
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .h(px(40.0))
                    .px(px(16.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(c(0x27272a))
                    .child(div().text_size(px(13.0)).font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(c(0xe4e4e7)).child(title))
                    .child(
                        div()
                            .id("overlay-modal-close")
                            .size(px(24.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(c(0xc42b1c)))
                            .child(icon("icons/lucide-x.svg", 10.0, c(0xa1a1aa)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.modal = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(strip)
            .child(grid)
            .child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(c(0x27272a))
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .id("overlay-modal-audio")
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .when(tab == Tab::Camera, |d| d.invisible())
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(modal) = this.modal.as_mut() {
                                    modal.audio = !modal.audio;
                                }
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .w(px(36.0))
                                    .h(px(20.0))
                                    .p(px(2.0))
                                    .rounded(px(10.0))
                                    .flex()
                                    .items_center()
                                    .bg(if share_audio { c(ACCENT) } else { c(0x3f3f46) })
                                    .when(share_audio, |d| d.justify_end())
                                    .child(div().size(px(16.0)).rounded_full().bg(tw::white())),
                            )
                            .child(div().text_size(px(12.0)).text_color(c(0xa1a1aa)).child(crate::i18n::tr("overlay.shareAudio"))),
                    )
                    .child(div().flex().gap(px(8.0)).child(
                        div()
                            .id("overlay-modal-cancel")
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .bg(c(0x27272a))
                            .hover(|s| s.bg(c(0x3f3f46)))
                            .text_size(px(12.0))
                            .text_color(c(0xa1a1aa))
                            .child(tr("common.cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.modal = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id("overlay-modal-share")
                            .px(px(16.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .bg(c(ACCENT))
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(tw::black())
                            .when(!can_share, |d| d.opacity(0.4))
                            .when(can_share, |d| d.cursor_pointer())
                            .child(crate::i18n::tr("voice.screenShare.share"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some((key, audio)) = this.modal.as_ref().and_then(|modal| modal.selected.clone().map(|key| (key, modal.audio))) {
                                    this.home.update(cx, |home, hcx| home.overlay_share(&key, audio, hcx));
                                    this.modal = None;
                                    cx.notify();
                                }
                            })),
                    )),
            );
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(c_a(0x000000, 0.6))
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _: &MouseDownEvent, _, cx| {
                        this.modal = None;
                        cx.notify();
                    }),
                )
                .child(panel)
                .into_any_element(),
        )
    }

    ///  of the passive overlay: the newest messages of the widget's channel, bottom up.
    fn passive_chat(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (messages, saved, chat) = {
            let home = self.home.read(cx);
            if home.overlay_app_active() || !home.overlay.prefs.chat.enabled || home.overlay.prefs.chat.channel_id.is_none() {
                return None;
            }
            (home.overlay.chat_messages.iter().cloned().collect::<Vec<_>>(), home.overlay.positions.chat, home.overlay.prefs.chat.clone())
        };
        let mut list = div().absolute().w(px(chat.width as f32)).h(px(chat.height as f32)).flex().flex_col().justify_end().overflow_hidden().gap(px(4.0));
        list = match saved {
            Some(point) => list.left(px(point.x)).top(px(point.y)),
            None => list.right(px(24.0)).bottom(px(24.0)),
        };
        let home = self.home.clone();
        let mut previous_author: Option<String> = None;
        for message in messages {
            // the application's own message row, a follow-up of the same author collapsed like in the chat
            if let Some(real) = message.message.as_ref() {
                let grouped = previous_author.as_deref() == Some(real.author_id.as_str()) && !real.author_id.is_empty();
                previous_author = Some(real.author_id.clone());
                list = list.child(home.update(cx, |home, hcx| home.passive_message_row(real, grouped, hcx)));
                continue;
            }
            previous_author = None;
            let avatar = home.update(cx, |home, hcx| home.avatar(message.avatar.as_deref(), &message.name, 24.0, 9.0, hcx));
            let mut body = div()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .min_w_0()
                .flex_1()
                .child(div().text_size(px(12.0)).font(crate::theme::inter(FontWeight::BOLD)).text_color(c(message.color.unwrap_or(0xe4e4e7))).overflow_hidden().whitespace_nowrap().text_ellipsis().child(SharedString::from(message.name.clone())));
            if !message.content.is_empty() {
                body = body.child(div().text_size(px(13.0)).line_height(px(18.0)).text_color(c(0xe4e4e7)).child(SharedString::from(message.content.clone())));
            }
            for (filename, url, image) in message.attachments.clone() {
                if image && !url.is_empty() {
                    let picture = home.update(cx, |home, hcx| home.avatar_shaped(Some(&url), &filename, 120.0, 11.0, Some(4.0), hcx));
                    body = body.child(div().mt(px(3.0)).child(picture));
                } else {
                    body = body.child(div().mt(px(3.0)).px(px(6.0)).py(px(2.0)).rounded(px(3.0)).bg(c_a(0x27272a, 0.6)).text_size(px(11.0)).text_color(c(0xa1a1aa)).child(SharedString::from(format!("📎 {filename}"))));
                }
            }
            list = list.child(div().id(gpui::SharedString::from(message.id.clone())).flex().items_start().gap(px(8.0)).py(px(4.0)).child(div().size(px(24.0)).flex_none().rounded_full().overflow_hidden().child(avatar)).child(body));
        }
        Some(list.into_any_element())
    }

    /// : the marker of where the chat widget will sit.
    fn chat_preview(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let saved = self.home.read(cx).overlay.positions.chat;
        let position = self.chat_moved.or(saved);
        let origin = position.unwrap_or(Point { x: 0.0, y: 0.0 });
        let label = self.chat.channel_name.as_ref().map(|name| format!("#{name}")).unwrap_or_else(|| crate::i18n::tr("overlay.chatHere").to_owned());
        // a sketch of three messages: round avatar, a short name and a longer line, the last one fading out
        let line = |w: f32, shade: u32, a: f32| div().w(px(w)).h(px(10.0)).rounded_full().bg(c_a(shade, a));
        let message = |a: f32, b: f32, fade: f32| {
            div()
                .flex()
                .items_start()
                .gap(px(10.0))
                .opacity(fade)
                .child(div().size(px(28.0)).flex_none().rounded_full().bg(c_a(0x3f3f46, 0.7)))
                .child(div().flex().flex_col().gap(px(6.0)).pt(px(2.0)).child(line(a, 0x71717a, 0.55)).child(line(b, 0x52525b, 0.55)))
        };
        let mut preview = div()
            .id("overlay-chat-preview")
            .absolute()
            .p(px(12.0))
            .rounded(px(16.0))
            .border_2()
            .border_dashed()
            .border_color(alpha(tw::white(), 0.16))
            .bg(c_a(0x141416, 0.82))
            .shadow_lg()
            .cursor_grab()
            .hover(|s| s.border_color(c_a(ACCENT, 0.55)));
        preview = match position {
            Some(point) => preview.left(px(point.x)).top(px(point.y)),
            None => preview.right(px(24.0)).bottom(px(80.0)),
        };
        preview
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.chat_drag = Some((f32::from(event.position.x) - origin.x, f32::from(event.position.y) - origin.y));
                    this.chat_moved = Some(origin);
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px(self.chat.width as f32))
                    .h(px(self.chat.height as f32))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .overflow_hidden()
                    // the header: the chat glyph on a tinted tile, the channel, and the grip that says the widget moves
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .pb(px(10.0))
                            .border_b_1()
                            .border_color(alpha(tw::white(), 0.08))
                            .child(
                                div()
                                    .size(px(28.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(8.0))
                                    .bg(c_a(ACCENT, 0.15))
                                    .child(icon("icons/solar-chat-square-bold-duotone.svg", 16.0, c(ACCENT))),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(px(13.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(c(0xfafafa))
                                    .child(SharedString::from(label)),
                            )
                            .child(div().flex().gap(px(3.0)).flex_none().children((0..3).map(|_| div().size(px(4.0)).rounded_full().bg(c_a(0xa1a1aa, 0.5))))),
                    )
                    .child(div().flex().flex_col().gap(px(14.0)).child(message(56.0, 144.0, 1.0)).child(message(40.0, 96.0, 0.75)).child(message(64.0, 112.0, 0.4))),
            )
            .into_any_element()
    }
}

impl Render for OverlayView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let home = self.home.clone();
        let (mode, saved, participants, self_mute, camera, screen) = {
            let home = home.read(cx);
            (home.overlay.mode, home.overlay.positions.participants, home.overlay_participants(), home.voice.self_mute, home.voice.camera_active(), home.voice.screen_active())
        };
        let interactive = mode == Mode::Interactive;
        if interactive {
            self.since.get_or_insert_with(Instant::now);
            if !self.focus.contains_focused(window, cx) {
                window.focus(&self.focus);
            }
        } else {
            self.since = None;
            self.modal = None;
            self.chat_open = false;
        }
        let connected = !participants.is_empty();

        let mut list = div().flex().flex_col().gap(px(if interactive { 8.0 } else { 4.0 }));
        for person in &participants {
            let user = person.user_id.parse::<i64>().ok();
            let avatar = home.update(cx, |home, hcx| home.avatar(person.avatar_url.as_deref(), &person.name, 28.0, 11.0, hcx));
            let name = crate::name_style::name(user, SharedString::from(person.name.clone()));
            if interactive {
                list = list.child(Self::row(avatar, name, person.speaking, person));
            } else {
                list = list.child(Self::pill(name, avatar, person.speaking, person.self_mute, person.self_deaf));
            }
        }

        let position = self.moved.or(saved);
        let mut root = div().id("overlay-root").size_full().relative().font(crate::theme::inter(gpui::FontWeight::NORMAL)).track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &jubbio_ui::focus::TabNext, window, cx| jubbio_ui::focus::cycle(window, cx, true)))
            .on_action(cx.listener(|_, _: &jubbio_ui::focus::TabPrev, window, cx| jubbio_ui::focus::cycle(window, cx, false)));
        if !interactive {
            let mut widget = div().absolute().flex().flex_col().p(px(12.0));
            widget = match position {
                Some(point) => widget.left(px(point.x)).top(px(point.y)),
                None => widget.left(px(24.0)).bottom(px(24.0)),
            };
            root = root.child(widget.child(list));
            let chat = self.passive_chat(cx);
            let direct = home.update(cx, |home, hcx| home.overlay_direct_card(hcx));
            // Native click-through sends input to the app underneath. GPUI can still
            // hit-test its cached pointer on redraw or receive macOS popup tracking
            // events, so keep all passive content out of those hit tests too.
            return root.children(chat).children(direct).child(div().absolute().inset_0().occlude());
        }

        // Interactive.
        let origin = position.unwrap_or(Point { x: 24.0, y: 60.0 });
        let widget = div()
            .id("overlay-widget")
            .absolute()
            .left(px(origin.x))
            .top(px(origin.y))
            .min_w(px(240.0))
            .p(px(8.0))
            .rounded(px(16.0))
            .border_2()
            .border_dashed()
            .border_color(alpha(tw::white(), 0.16))
            .bg(c_a(0x141416, 0.82))
            .shadow_lg()
            .cursor_grab()
            .hover(|s| s.border_color(c_a(ACCENT, 0.55)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.drag = Some((f32::from(event.position.x) - origin.x, f32::from(event.position.y) - origin.y));
                    this.moved = Some(origin);
                    cx.notify();
                }),
            )
            // the grip: three dots that say the widget can be moved
            .child(div().w_full().flex().justify_center().pb(px(4.0)).child(div().flex().gap(px(3.0)).children((0..3).map(|_| div().size(px(4.0)).rounded_full().bg(c_a(0xa1a1aa, 0.5))))))
            .child(list);

        root = root
            .bg(c_a(0x000000, 0.5))
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    if this.modal.is_some() {
                        this.modal = None;
                    } else if this.chat_open {
                        this.close_chat_menu(cx);
                    } else if this.home.read(cx).overlay.card.is_some() {
                        this.home.update(cx, |home, hcx| home.overlay_card_close(hcx));
                    } else {
                        this.home.update(cx, |home, hcx| home.overlay_close(hcx));
                    }
                    cx.notify();
                }
            }))
            // a click on the empty screen closes the menu and the overlay
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.close_chat_menu(cx);
                    this.home.update(cx, |home, hcx| {
                        if home.overlay.card.is_some() {
                            home.overlay_card_close(hcx);
                        } else {
                            home.overlay_close(hcx);
                        }
                    });
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if let Some((dx, dy)) = this.drag {
                    this.moved = Some(Point { x: (f32::from(event.position.x) - dx).max(0.0), y: (f32::from(event.position.y) - dy).max(0.0) });
                    cx.notify();
                }
                if let Some((dx, dy)) = this.card_drag {
                    this.card_moved = Some(Point { x: (f32::from(event.position.x) - dx).max(0.0), y: (f32::from(event.position.y) - dy).max(0.0) });
                    cx.notify();
                }
                if let Some((dx, dy)) = this.chat_drag {
                    this.chat_moved = Some(Point { x: (f32::from(event.position.x) - dx).max(0.0), y: (f32::from(event.position.y) - dy).max(0.0) });
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if this.card_drag.take().is_some() {
                        cx.notify();
                    }
                    let widget = this.drag.take().and(this.moved);
                    let chat = this.chat_drag.take().and(this.chat_moved);
                    if widget.is_some() || chat.is_some() {
                        this.home.update(cx, |home, _| {
                            if let Some(point) = widget {
                                home.overlay.positions.participants = Some(point);
                            }
                            if let Some(point) = chat {
                                home.overlay.positions.chat = Some(point);
                            }
                            super::positions::save(&home.overlay.positions);
                        });
                        cx.notify();
                    }
                }),
            );
        if connected {
            root = root.child(widget);
        }
        if self.chat.enabled {
            root = root.child(self.chat_preview(cx));
        }
        if let Some(card) = self.mini_card(window, cx) {
            root = root.child(card);
        }
        root = root.child(self.top_bar(cx));
        let layers = self.page_layers(window, cx);
        root = root.child(self.control_bar(connected, self_mute, camera, screen, cx));
        if let Some(modal) = self.source_modal(cx) {
            root = root.child(modal);
        }
        // above everything else: what the page opens (user details, menus, the gallery, dialogs)
        root.children(layers)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{size, AppContext, Modifiers};

    #[gpui::test]
    fn passive_overlay_ignores_message_hover_and_nested_clicks(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let home = cx.new(|cx| {
            let mut home = HomeView::create(cx, false);
            home.overlay.mode = Mode::Passive;
            home.overlay.main_active = false;
            home.overlay.prefs.enabled = true;
            home.overlay.prefs.chat.enabled = true;
            home.overlay.prefs.chat.channel_id = Some("42".into());
            assert!(home.overlay_chat_message(&serde_json::json!({
                "message_id":"123", "channel_id":"42", "author_id":"7", "content":"```js\nexample\n```"
            })));
            home
        });
        let (_, cx) = cx.add_window_view(|_, cx| OverlayView::new(home.clone(), cx));
        cx.simulate_resize(size(px(1024.0), px(768.0)));
        cx.update(|window, cx| window.draw(cx).clear());
        let body = cx.debug_bounds("message-body-123").unwrap();
        cx.simulate_mouse_move(body.center(), None, Modifiers::none());
        cx.run_until_parked();
        home.read_with(cx, |home, _| assert!(home.message_ui.hovered_message.is_none()));

        let copy = cx.debug_bounds("code-copy-button").unwrap();
        cx.simulate_click(copy.center(), Modifiers::none());
        cx.run_until_parked();
        cx.update(|_, cx| assert!(cx.read_from_clipboard().is_none()));

        // The same message can already be hovered in the main window.
        home.update(cx, |home, cx| {
            home.message_ui.hovered_message = Some("123".into());
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear());
        assert!(cx.debug_bounds("message-action-more-123").is_none());
        home.read_with(cx, |home, _| assert_eq!(home.message_ui.hovered_message.as_deref(), Some("123")));
    }
}
