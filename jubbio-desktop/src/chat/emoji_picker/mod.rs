//! The emoji / GIF picker popover (web `EmojiPicker.tsx`): a popover anchored to the emoji button of
//! the message input (`align="end"`, `side="bottom"`, `sideOffset=8`, flipped above when it does not
//! fit), `min(500px, 100vw - 2rem)` wide and `min(420px, 50vh)` tall, with the emoji section or the GIF
//! section on top and the Emoji / GIF mode selector at the bottom. The same popover (without the GIF
//! mode) serves the "add reaction" button of a message.
mod gif;
mod prefs;
mod section;
pub(crate) mod sprites;

use crate::{app_api::Message, home::HomeView, theme::{alpha, Theme}, ui::icon};
use gpui::{
    div, point, prelude::*, px, relative, AnyElement, Bounds, Context, Corner, FontWeight, Pixels, Window,
};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Emoji,
    Gif,
}

pub(crate) enum Source {
    /// The message input's emoji / GIF buttons.
    Compose,
    /// A message's "add reaction" button (`hideGif`).
    Reaction(Message),
    /// The custom status bubble of the profile settings (`hideGif`).
    Status,
    PopoverStatus(gpui::Entity<crate::input::TextInput>),
    Field(gpui::Entity<crate::input::TextInput>),
    AppendField(gpui::Entity<crate::input::TextInput>),
    /// The emoji of the forum tag dialog in the channel settings (`hideGif`).
    ForumTag,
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
        matches!(self.source, Source::Reaction(_) | Source::Status | Source::PopoverStatus(_) | Source::Field(_) | Source::AppendField(_) | Source::ForumTag)
    }
}

impl HomeView {
    pub(crate) fn open_field_emoji_picker(&mut self, input: gpui::Entity<crate::input::TextInput>, anchor: Bounds<Pixels>, cx: &mut Context<Self>) {
        self.open_emoji_picker(Source::Field(input), Mode::Emoji, None, String::new(), anchor, cx);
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

    fn open_emoji_picker(
        &mut self,
        source: Source,
        mode: Mode,
        guild: Option<String>,
        channel: String,
        anchor: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        sprites::start_loading(self.scale_factor > 1.25);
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
        if mode == Mode::Gif {
            self.gif_picker_opened(cx);
        }
        // Redraw until the sprite sheet is decoded.
        if !sprites::ready() {
            cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(Duration::from_millis(40)).await;
                let keep = this
                    .update(cx, |this, cx| {
                        cx.notify();
                        this.message_ui.emoji_picker.is_some() && !sprites::ready()
                    })
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            })
            .detach();
        }
        cx.notify();
    }

    pub(crate) fn close_emoji_picker(&mut self, cx: &mut Context<Self>) {
        if self.message_ui.emoji_picker.take().is_some() {
            cx.notify();
        }
    }

    /// Web `handleSelect`: the emoji goes to the message input (or becomes a reaction) and the
    /// popover closes.
    pub(crate) fn emoji_picker_select(&mut self, emoji: String, cx: &mut Context<Self>) {
        let Some(picker) = self.message_ui.emoji_picker.take() else { return };
        match picker.source {
            Source::AppendField(input) => input.update(cx, |input, cx| input.append_text(&emoji, cx)),
            Source::Field(input) => { input.update(cx, |input, cx| input.insert_text(&emoji, cx)); }
            Source::Compose => {
                self.composer.update(cx, |input, cx| input.insert_text(&emoji, cx));
            }
            Source::ForumTag => self.cs_tag_emoji_picked(emoji, cx),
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
            Source::Status => !self.settings.as_ref().and_then(|state| state.profile.as_ref()).is_some_and(|draft| draft.status_editing),
            Source::PopoverStatus(input) => !self.user_popover.as_ref().and_then(|state| state.status_editor.as_ref())
                .is_some_and(|(owner, _)| owner == input),
            _ => false,
        };
        if editor_gone {
            self.message_ui.emoji_picker = None;
            return None;
        }
        if !matches!(picker.source, Source::Status | Source::PopoverStatus(_) | Source::Field(_) | Source::AppendField(_) | Source::ForumTag)
            && !self
                .open_scope()
                .is_some_and(|(guild, channel)| guild == picker.guild && channel == picker.channel)
        {
            self.message_ui.emoji_picker = None;
            return None;
        }
        let viewport = window.viewport_size();
        let (vw, vh) = (f32::from(viewport.width), f32::from(viewport.height));
        let width = (vw - 32.0).min(500.0);
        let height = 420.0f32.min(vh * 0.5);
        let anchor = picker.anchor;
        let (mode, hide_gif) = (picker.mode, picker.hide_gif());
        let (mode_from, mode_changed) = (picker.mode_from, picker.mode_changed);
        let priority = match picker.source {
            Source::Field(_) | Source::AppendField(_) | Source::ForumTag => 230,
            Source::PopoverStatus(_) => 30,
            _ => 20,
        };

        // side = bottom, align = end, sideOffset = 8, flipped above when it does not fit.
        let below = f32::from(anchor.bottom()) + 8.0 + height + 16.0 <= vh;
        let (position, corner) = if below {
            (point(anchor.right(), anchor.bottom() + px(8.0)), Corner::TopRight)
        } else {
            (point(anchor.right(), anchor.top() - px(8.0)), Corner::BottomRight)
        };

        let body = match mode {
            Mode::Emoji => self.emoji_section(width, height - if hide_gif { 0.0 } else { 56.0 }, window, cx),
            Mode::Gif => self.gif_section(width, cx),
        };

        let progress = (mode_changed.elapsed().as_secs_f32() / MODE_SLIDE.as_secs_f32()).clamp(0.0, 1.0);
        if progress < 1.0 {
            window.request_animation_frame();
        }
        // ease-out
        let eased = 1.0 - (1.0 - progress).powi(3);
        let (from, to) = (if mode_from == Mode::Emoji { 0.0 } else { 1.0 }, if mode == Mode::Emoji { 0.0 } else { 1.0 });
        let slide = from + (to - from) * eased;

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
                .when(active, |d| {
                    d.child(
                        div()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::accent_primary_text())
                            .child(label),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(picker) = this.message_ui.emoji_picker.as_mut() {
                        if picker.mode != target {
                            set_mode(picker, target);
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
            div().flex_none().bg(alpha(Theme::surface_base(), 0.6)).p(px(6.0)).child(
                div()
                    .relative()
                    .flex()
                    .rounded(px(12.0))
                    .bg(alpha(Theme::surface_overlay(), 0.6))
                    .p(px(4.0))
                    // The sliding indicator (`translateX(0%|100%)`, half the track wide).
                    .child(
                        div().absolute().inset_0().p(px(4.0)).child(
                            div().relative().size_full().child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(relative(0.5 * slide))
                                    .w(relative(0.5))
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(Theme::accent_border())
                                    .bg(Theme::accent_subtle()),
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
                    )),
            )
        });

        let view = cx.entity().downgrade();
        let trigger = anchor;
        let content = div()
            .id("emoji-picker")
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
            .child(div().flex_1().min_h_0().overflow_hidden().child(body))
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
                    let _ = view.update(cx, |this, cx| this.close_emoji_picker(cx));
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
