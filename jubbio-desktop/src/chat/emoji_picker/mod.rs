//! Shared emoji, GIF and sticker picker. Reactions and profile fields only show emojis.
mod gif;
pub(super) mod prefs;
mod section;
pub(crate) mod sprites;

use crate::{app_api::Message, home::HomeView, theme::{alpha, Theme}, ui::icon};
use gpui::{
    div, point, prelude::*, px, relative, AnyElement, Bounds, Context, Corner, FontWeight, Pixels, Window,
};
use std::time::{Duration, Instant};

// 44 px tab strip with a 12 px gap above and below.
pub(super) const TAB_CLEARANCE: f32 = 68.0;
pub(super) const COMPOSER_WIDTH: f32 = 576.0;
const WINDOW_GAP: f32 = 16.0;

// Keep all three tabs on the same anchor, including when the members pane changes width.
fn composer_right(viewport: f32, center: f32, width: f32) -> f32 {
    (center + width / 2.0).clamp(WINDOW_GAP + width, (viewport - WINDOW_GAP).max(WINDOW_GAP + width))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Emoji,
    Gif,
    Stickers,
}

pub(crate) enum Source {
    /// The message input's emoji / GIF buttons.
    Compose,
    /// Scoped to the active voice board, never to a chat draft.
    Tuval(u64),
    /// A message's "add reaction" button (`hideGif`).
    Reaction(Message),
    /// The custom status bubble of the profile settings (`hideGif`).
    Status,
    PopoverStatus(gpui::Entity<crate::input::TextInput>),
    Field(gpui::Entity<crate::input::TextInput>),
    EventField(gpui::Entity<crate::input::TextInput>),
    AppendField(gpui::Entity<crate::input::TextInput>),
    /// The emoji of the forum tag dialog in the channel settings (`hideGif`).
    ForumTag,
    RoleIcon(gpui::EntityId),
}

pub(crate) struct EmojiPickerState {
    pub source: Source,
    pub guild: Option<String>,
    pub channel: String,
    pub mode: Mode,
    mode_from: Mode,
    mode_changed: Instant,
    pub anchor: Bounds<Pixels>,
    pub section: section::EmojiSection,
    pub gif: gif::GifSection,
}

const MODE_SLIDE: Duration = Duration::from_millis(300);

impl EmojiPickerState {
    fn hide_gif(&self) -> bool {
        matches!(self.source, Source::Reaction(_) | Source::Status | Source::PopoverStatus(_) | Source::Field(_) | Source::EventField(_) | Source::AppendField(_) | Source::ForumTag | Source::RoleIcon(_))
    }
}

pub(crate) fn picker_input(placeholder: &'static str, cx: &mut Context<crate::input::TextInput>) -> crate::input::TextInput {
    crate::input::TextInput::new(placeholder, false, cx)
        .with_text_size(15.0)
        .with_colors(Theme::text_primary(), Theme::text_muted())
        .with_placeholder_alpha(1.0)
}

pub(crate) fn picker_header() -> gpui::Div {
    // Stretch across the picker column. A percentage width can resolve to the
    // controls' intrinsic width while the anchored popover is being measured.
    div()
        .flex_none()
        .flex()
        .items_center()
        .h(px(48.0))
        .gap(px(4.0))
        .pr(px(8.0))
        .bg(alpha(Theme::surface_base(), 0.4))
}

pub(crate) fn picker_search(
    search: &gpui::Entity<crate::input::TextInput>,
    trailing: Option<AnyElement>,
    window: &Window,
    cx: &mut Context<HomeView>,
) -> gpui::Div {
    let focused = search.read(cx).is_focused(window);
    let has_query = !search.read(cx).text().is_empty();
    let input = search.clone();
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .pl(px(14.0))
        .flex()
        .items_center()
        .gap(px(14.0))
        .text_size(px(15.0))
        .cursor_text()
        .on_mouse_down(gpui::MouseButton::Left, {
            let search = input.clone();
            move |_, window, cx| search.update(cx, |field, _| field.focus(window))
        })
        .child(icon("icons/solar-magnifer-bold.svg", 20.0, if focused { Theme::text_secondary() } else { Theme::text_tertiary() }))
        .child(div().flex_1().min_w_0().child(search.clone()))
        .children(trailing)
        .when(has_query, |row| {
            row.child(
                div()
                    .id("picker-clear")
                    .size(px(36.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(Theme::surface_inset()))
                    .child(icon("icons/lucide-x.svg", 20.0, Theme::text_secondary()))
                    .on_click(cx.listener(move |_, _, window, cx| {
                        input.update(cx, |input, cx| {
                            input.set_text("", cx);
                            input.focus(window);
                            cx.emit(crate::input::Edited);
                        });
                    })),
            )
        })
}

impl HomeView {
    pub(crate) fn open_role_icon_emoji(&mut self, anchor: Bounds<Pixels>, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else { return };
        let Some(form) = state.roles.as_ref().and_then(|r| r.form.as_ref()) else { return };
        self.open_emoji_picker(Source::RoleIcon(form.name.entity_id()), Mode::Emoji, Some(state.guild_id.clone()), String::new(), anchor, cx);
    }

    pub(crate) fn open_field_emoji_picker(&mut self, input: gpui::Entity<crate::input::TextInput>, anchor: Bounds<Pixels>, cx: &mut Context<Self>) {
        let source = if self.guild_suggestions.owns_event_input(&input) {
            Source::EventField(input)
        } else {
            Source::Field(input)
        };
        self.open_emoji_picker(source, Mode::Emoji, None, String::new(), anchor, cx);
    }
    pub(crate) fn open_append_emoji_picker(&mut self, input: gpui::Entity<crate::input::TextInput>, anchor: Bounds<Pixels>, cx: &mut Context<Self>) {
        self.open_emoji_picker(Source::AppendField(input), Mode::Emoji, None, String::new(), anchor, cx);
    }

    pub(crate) fn close_append_emoji_picker(
        &mut self,
        title: &gpui::Entity<crate::input::TextInput>,
        content: &gpui::Entity<crate::input::TextInput>,
        cx: &mut Context<Self>,
    ) {
        if self.message_ui.emoji_picker.as_ref().is_some_and(|picker|
            matches!(&picker.source, Source::AppendField(input) if input == title || input == content)
        ) {
            self.close_emoji_picker(cx);
        }
    }

    /// The emoji button (`mode == Emoji`) or the GIF button of the message input.
    pub(crate) fn toggle_composer_picker(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if let Some(picker) = self.message_ui.emoji_picker.as_mut() {
            if matches!(picker.source, Source::Compose) && picker.mode != mode {
                set_mode(picker, mode);
                if mode == Mode::Stickers { self.open_sticker_panel(None, cx); }
                if mode == Mode::Gif {
                    self.gif_picker_opened(cx);
                }
                cx.notify();
                return;
            }
            self.message_ui.emoji_picker = None;
            cx.notify();
            return;
        }
        let Some((guild, channel)) = self.open_scope() else { return };
        // The popover hangs off the emoji button, also when it was opened from the GIF button.
        let anchor = crate::ui::anchor::bounds("composer-emoji").unwrap_or_default();
        self.open_emoji_picker(Source::Compose, mode, guild, channel, anchor, cx);
    }

    pub(crate) fn open_status_emoji_picker(
        &mut self,
        anchor: Bounds<Pixels>,
        popover_input: Option<gpui::Entity<crate::input::TextInput>>,
        cx: &mut Context<Self>,
    ) {
        if self.close_status_emoji_picker(popover_input.is_some(), cx) {
            return;
        }
        let source = popover_input.map_or(Source::Status, Source::PopoverStatus);
        self.open_emoji_picker(source, Mode::Emoji, None, String::new(), anchor, cx);
    }

    pub(crate) fn close_status_emoji_picker(&mut self, popover: bool, cx: &mut Context<Self>) -> bool {
        let open = self.message_ui.emoji_picker.as_ref().is_some_and(|picker| {
            matches!((&picker.source, popover), (Source::PopoverStatus(_), true) | (Source::Status, false))
        });
        if open {
            self.close_emoji_picker(cx);
        }
        open
    }

    /// The emoji button of the forum tag dialog.
    pub(crate) fn open_tag_emoji_picker(&mut self, anchor: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.message_ui.emoji_picker.is_some() {
            self.message_ui.emoji_picker = None;
            cx.notify();
            return;
        }
        self.open_emoji_picker(Source::ForumTag, Mode::Emoji, None, String::new(), anchor, cx);
    }

    /// The "add reaction" button of a message: emoji only.
    pub(crate) fn open_reaction_emoji_picker(&mut self, message: &Message, anchor: Bounds<Pixels>, cx: &mut Context<Self>) {
        let scope = self.open_scope().and_then(|(guild, _)| guild);
        if !self.guard_moderation(crate::moderation_ui::Action::MessageReact, scope.as_deref(), cx) { return; }
        let Some((guild, channel)) = self.open_scope() else { return };
        self.open_emoji_picker(Source::Reaction(message.clone()), Mode::Emoji, guild, channel, anchor, cx);
    }

    pub(crate) fn open_emoji_picker(
        &mut self,
        source: Source,
        mode: Mode,
        guild: Option<String>,
        channel: String,
        anchor: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let section = section::EmojiSection::new(cx);
        let gif = gif::GifSection::new(cx);
        self.message_ui.emoji_picker = Some(EmojiPickerState {
            source,
            guild: guild.clone(),
            channel,
            mode,
            mode_from: mode,
            mode_changed: Instant::now() - MODE_SLIDE,
            anchor,
            section,
            gif,
        });
        self.load_guild_emojis_for_picker(guild, cx);
        if mode == Mode::Stickers { self.open_sticker_panel(None, cx); }
        if mode == Mode::Gif {
            self.gif_picker_opened(cx);
        }
        cx.notify();
    }

    pub(crate) fn close_emoji_picker(&mut self, cx: &mut Context<Self>) {
        if self.message_ui.emoji_picker.take().is_some() {
            cx.notify();
        }
    }

    /// Only the composer supports multiple picks. Preserve its search and scroll position.
    pub(crate) fn emoji_picker_select(&mut self, emoji: String, shift: bool, cx: &mut Context<Self>) {
        if let Some(picker) = self.message_ui.emoji_picker.as_ref().filter(|p| matches!(p.source, Source::Compose)) {
            if !self.open_scope().is_some_and(|(guild, channel)| guild == picker.guild && channel == picker.channel) {
                self.close_emoji_picker(cx);
                return;
            }
            if shift {
                self.composer.update(cx, |input, cx| input.insert_text(&emoji, cx));
                cx.notify();
                return;
            }
        }
        let Some(picker) = self.message_ui.emoji_picker.take() else { return };
        match picker.source {
            Source::Tuval(token) => self.tuval_emoji(token, emoji, cx),
            Source::AppendField(input) => input.update(cx, |input, cx| input.append_text(&emoji, cx)),
            Source::Field(input) | Source::EventField(input) => { input.update(cx, |input, cx| input.insert_text(&emoji, cx)); }
            Source::Compose => {
                self.composer.update(cx, |input, cx| input.insert_text(&emoji, cx));
            }
            Source::ForumTag => self.cs_tag_emoji_picked(emoji, cx),
            Source::RoleIcon(id) => self.ss_role_set_emoji(id, emoji, cx),
            Source::Status => {
                if let Some(draft) = self.settings.as_mut().and_then(|s| s.profile.as_mut()) {
                    draft.status_emoji = emoji;
                }
            }
            Source::PopoverStatus(input) => {
                if let Some((_, selected)) = self.user_popover.as_mut().and_then(|state| state.status_editor.as_mut())
                    .filter(|(owner, _)| owner == &input)
                {
                    *selected = emoji;
                }
            }
            Source::Reaction(message) => {
                if self
                    .open_scope()
                    .is_some_and(|(guild, channel)| guild == picker.guild && channel == picker.channel)
                {
                    self.add_message_reaction(&message.id, &emoji, cx);
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn emoji_picker_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let picker = self.message_ui.emoji_picker.as_ref()?;
        let editor_gone = match &picker.source {
            Source::Tuval(token) => !self.tuval_picker_active(*token),
            Source::EventField(input) => !self.guild_suggestions.owns_event_input(input),
            Source::RoleIcon(id) => !self.server_settings.as_ref().filter(|s| s.active == "roles")
                .and_then(|s| s.roles.as_ref()?.form.as_ref()).is_some_and(|f| f.name.entity_id() == *id && f.tab == "general"),
            Source::Status => !self.settings.as_ref().and_then(|state| state.profile.as_ref()).is_some_and(|draft| draft.status_editing),
            Source::PopoverStatus(input) => !self.user_popover.as_ref().and_then(|state| state.status_editor.as_ref())
                .is_some_and(|(owner, _)| owner == input),
            _ => false,
        };
        if editor_gone {
            self.message_ui.emoji_picker = None;
            return None;
        }
        if !matches!(picker.source, Source::Tuval(_) | Source::Status | Source::PopoverStatus(_) | Source::Field(_) | Source::EventField(_) | Source::AppendField(_) | Source::ForumTag | Source::RoleIcon(_))
            && !self
                .open_scope()
                .is_some_and(|(guild, channel)| guild == picker.guild && channel == picker.channel)
        {
            self.message_ui.emoji_picker = None;
            return None;
        }
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let (mode, hide_gif) = (picker.mode, picker.hide_gif());
        let compose = matches!(picker.source, Source::Compose);
        let tuval = matches!(picker.source, Source::Tuval(_));
        let allow_stickers = if tuval {
            self.tuval_stickers_allowed(false)
        } else {
            compose && self.message_channel_permission(crate::permissions::SEND_STICKERS)
        };
        if mode == Mode::Stickers && !allow_stickers && !self.message_ui.sticker_panel.as_ref().is_some_and(|p| compose && p.previewing_pack()) {
            self.close_emoji_picker(cx);
            return None;
        }
        let tab_count = if allow_stickers { 3.0 } else { 2.0 };
        let width = (vw - 2.0 * WINDOW_GAP).clamp(0.0, if compose || tuval { COMPOSER_WIDTH } else { 500.0 });
        let anchor = if compose {
            crate::ui::anchor::bounds("composer-emoji").unwrap_or(picker.anchor)
        } else {
            picker.anchor
        };
        let right = if compose || tuval {
            px(composer_right(vw, f32::from(anchor.center().x), width))
        } else {
            anchor.right()
        };
        let height = if hide_gif {
            420.0f32.min(vh * 0.5)
        } else {
            let space = f32::from(anchor.top()).max(vh - f32::from(anchor.bottom())) - 24.0;
            530.0f32.min(vh * 0.75).min(space.max(0.0))
        };
        let (mode_from, mode_changed) = (picker.mode_from, picker.mode_changed);
        let priority = match picker.source {
            Source::Tuval(_) => 300,
            Source::EventField(_) => 290, // Above the scheduled event dialog (280).
            Source::Field(_) | Source::AppendField(_) | Source::ForumTag | Source::RoleIcon(_) => 230,
            Source::PopoverStatus(_) => 30,
            _ => 20,
        };

        // Prefer the space above the composer. Other triggers still open below when possible.
        let below = (!compose || f32::from(anchor.top()) < height + 8.0 + WINDOW_GAP)
            && f32::from(anchor.bottom()) + 8.0 + height + WINDOW_GAP <= vh;
        let (position, corner) = if below {
            (point(right, anchor.bottom() + px(8.0)), Corner::TopRight)
        } else {
            (point(right, anchor.top() - px(8.0)), Corner::BottomRight)
        };

        if mode == Mode::Stickers {
            if let Some(dialog) = self.sticker_dialog(false, cx) { return Some(dialog); }
        }
        let body = match mode {
            Mode::Emoji => self.emoji_section(width, height - if hide_gif { 0.0 } else { TAB_CLEARANCE }, window, cx),
            Mode::Gif => self.gif_section(width, window, cx),
            Mode::Stickers => self.sticker_panel_body(None, window, cx),
        };

        let progress = (mode_changed.elapsed().as_secs_f32() / MODE_SLIDE.as_secs_f32()).clamp(0.0, 1.0);
        if progress < 1.0 {
            window.request_animation_frame();
        }
        // ease-out
        let eased = 1.0 - (1.0 - progress).powi(3);
        let (from, to) = (mode_from as u8 as f32, mode as u8 as f32);
        let slide = (from + (to - from) * eased).min(tab_count - 1.0);

        let tab = |id: &'static str, glyph: AnyElement, label: &'static str, active: bool, target: Mode, cx: &mut Context<Self>| {
            div()
                .id(id)
                .relative()
                .flex_1()
                .h(px(36.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .child(glyph)
                .child(
                    div()
                        .text_size(px(12.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(if active { Theme::accent_primary_text() } else { Theme::text_muted() })
                        .child(label),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(picker) = this.message_ui.emoji_picker.as_mut() {
                        if picker.mode != target {
                            set_mode(picker, target);
                            if target == Mode::Stickers { this.open_sticker_panel(None, cx); }
                            if target == Mode::Gif {
                                this.gif_picker_opened(cx);
                            }
                            cx.notify();
                        }
                    }
                }))
        };
        let glyph_color = |active: bool| if active { Theme::accent_primary_text() } else { Theme::text_muted() };
        let selector = (!hide_gif).then(|| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .flex()
                .justify_center()
                .pt(px(20.0))
                .pb(px(12.0))
                .px(px(12.0))
                .bg(gpui::linear_gradient(
                    0.0,
                    gpui::linear_color_stop(alpha(Theme::surface_raised(), 0.95), 0.0),
                    gpui::linear_color_stop(alpha(Theme::surface_raised(), 0.0), 1.0),
                ))
                .child(
                    div()
                        .relative()
                        .occlude()
                        .w_full()
                        .max_w(px(400.0))
                        .flex()
                        .rounded(px(16.0))
                        .border_1()
                        .border_color(Theme::border_default())
                        .bg(crate::theme::with_alpha(Theme::surface_overlay(), 0.98))
                        .shadow_md()
                        .p(px(4.0))
                        .child(
                            div().absolute().inset_0().p(px(4.0)).child(
                                div().relative().size_full().child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .bottom_0()
                                        .left(relative(slide / tab_count))
                                        .w(relative(1.0 / tab_count))
                                        .rounded(px(12.0))
                                        .bg(jubbio_ui::raised_active_bg())
                                        .child(jubbio_ui::raised_edge(12.0).active()),
                                ),
                            ),
                        )
                        .child(tab(
                            "picker-mode-emoji",
                            icon("icons/solar-emoji-funny-circle-bold.svg", 20.0, glyph_color(mode == Mode::Emoji)).into_any_element(),
                            "Emoji",
                            mode == Mode::Emoji,
                            Mode::Emoji,
                            cx,
                        ))
                        .child(tab(
                            "picker-mode-gif",
                            icon("icons/icon-gif.svg", 20.0, glyph_color(mode == Mode::Gif)).into_any_element(),
                            "GIF",
                            mode == Mode::Gif,
                            Mode::Gif,
                            cx,
                        ))
                        .when(allow_stickers, |row| row.child(tab(
                            "picker-mode-stickers",
                            icon("icons/sticker.svg", 20.0, glyph_color(mode == Mode::Stickers)).into_any_element(),
                            crate::i18n::tr("stickers.title"),
                            mode == Mode::Stickers,
                            Mode::Stickers,
                            cx,
                        ))),
                )
        });

        let view = cx.entity().downgrade();
        let trigger = anchor;
        let content = div()
            .id("emoji-picker")
            .relative()
            .w(px(width))
            .h(px(height))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(6.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(crate::theme::with_alpha(Theme::surface_raised(), 1.0))
            .shadow_lg()
            .child(
                div().flex_1().min_h_0().overflow_hidden()
                    .when(!hide_gif && mode == Mode::Emoji, |d| d.pb(px(TAB_CLEARANCE)))
                    .child(body),
            )
            .children(selector);
        Some(
            crate::ui::popover(position)
                .anchor(corner)
                .priority(priority)
                .bare()
                .on_dismiss(move |window, cx| {
                    // A press on the trigger toggles the popover itself.
                    if trigger.contains(&window.mouse_position()) {
                        return;
                    }
                    let _ = view.update(cx, |this, cx| {
                        // A pack dropdown can extend beyond the picker on short windows.
                        if !this.open_menu.as_ref().is_some_and(|open| matches!(open.owner, crate::menus::Owner::StickerPack(_))) {
                            this.close_emoji_picker(cx);
                        }
                    });
                })
                .child(content)
                .into_any_element(),
        )
    }
}

fn set_mode(picker: &mut EmojiPickerState, mode: Mode) {
    picker.mode_from = picker.mode;
    picker.mode = mode;
    picker.mode_changed = Instant::now();
}

#[test]
fn emoji_picker_centers_the_composer_and_keeps_both_edges_visible() {
    assert_eq!(composer_right(1278.0, 786.0, COMPOSER_WIDTH), 1074.0);
    assert_eq!(composer_right(1278.0, 1210.0, COMPOSER_WIDTH), 1262.0);
    assert_eq!(composer_right(1278.0, 120.0, COMPOSER_WIDTH), 592.0);
    assert_eq!(composer_right(480.0, 460.0, 448.0), 464.0);
}
