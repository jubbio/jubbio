//! Shared account/server biography editor, using the web formatting delimiters and translations.
use crate::{input::TextInput, theme::Theme};
use super::tooltip::SimpleTooltip;
use gpui::{div, prelude::*, px, App, ElementId, Entity, IntoElement, MouseButton, SharedString, Window};

#[derive(IntoElement)]
pub struct BioEditor {
    id: ElementId,
    input: Entity<TextInput>,
    label: Option<SharedString>,
}

impl BioEditor {
    pub fn new(id: impl Into<ElementId>, input: &Entity<TextInput>) -> Self {
        Self { id: id.into(), input: input.clone(), label: None }
    }
    pub fn label(mut self, label: impl Into<SharedString>) -> Self { self.label = Some(label.into()); self }
}

impl RenderOnce for BioEditor {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focused = self.input.read(cx).is_focused(window);
        let formats = [
            ("B", "chat.boldLabel", "**", "**"),
            ("I", "chat.italicLabel", "*", "*"),
            ("U", "chat.underlineLabel", "__", "__"),
            ("S", "chat.strikethroughLabel", "~~", "~~"),
            ("◉", "chat.spoilerLabel", "||", "||"),
            ("H", "chat.headerLabel", "# ", ""),
            ("-#", "chat.subtextLabel", "-# ", ""),
            ("❞", "chat.quoteLabel", "> ", ""),
            ("❞❞", "chat.blockquoteLabel", ">>> ", ""),
            ("{}", "chat.inlineCodeLabel", "`", "`"),
            ("</>", "chat.codeBlockLabel", "```\n", "\n```"),
        ];
        let mut toolbar = div().id((self.id.clone(), "toolbar")).w_full().min_w_0().flex().items_center().overflow_x_scroll().gap(px(2.0)).p(px(4.0));
        for (index, (glyph, key, prefix, suffix)) in formats.into_iter().enumerate() {
            let input = self.input.clone();
            toolbar = toolbar.child(div().id((self.id.clone(), SharedString::from(index.to_string()))).size(px(28.0)).flex_none()
                .flex().items_center().justify_center().rounded(px(4.0)).cursor_pointer()
                .text_size(px(12.0)).text_color(Theme::text_tertiary())
                .hover(|s| s.bg(Theme::interactive_hover()).text_color(Theme::text_primary()))
                .simple_tooltip(format!("bio-format-{key}"), crate::i18n::tr(key).to_owned())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| input.update(cx, |input, cx| input.format_selection(prefix, suffix, window, cx)))
                .child(match index {
                    0 => super::icon("icons/format-bold.svg", 16.0, Theme::text_tertiary()).into_any_element(),
                    1 => super::icon("icons/format-italic.svg", 16.0, Theme::text_tertiary()).into_any_element(),
                    2 => super::icon("icons/format-underline.svg", 16.0, Theme::text_tertiary()).into_any_element(),
                    3 => super::icon("icons/format-strikethrough.svg", 16.0, Theme::text_tertiary()).into_any_element(),
                    4 => super::icon("icons/format-spoiler.svg", 16.0, Theme::text_tertiary()).into_any_element(),
                    7 => super::icon("icons/format-quote.svg", 16.0, Theme::text_tertiary()).into_any_element(),
                    8 => super::icon("icons/format-blockquote.svg", 16.0, Theme::text_tertiary()).into_any_element(),
                    10 => super::icon("icons/format-codeblock.svg", 16.0, Theme::text_tertiary()).into_any_element(),
                    _ => div().child(glyph).into_any_element(),
                }));
            if index == 4 || index == 8 {
                toolbar = toolbar.child(div().w(px(1.0)).h(px(16.0)).mx(px(2.0)).flex_none().bg(Theme::border_default()));
            }
        }
        div().w_full().min_w_0().flex_none().flex().flex_col().gap(px(6.0))
            .children(self.label.map(|text| div().text_size(px(14.0)).text_color(Theme::text_tertiary()).child(text)))
            .child(jubbio_ui::Textarea::new((self.id.clone(), "frame")).focused(focused)
                .child(div().w_full().min_w_0().flex().flex_col().child(toolbar)
                    .child(super::Field::new(self.id, &self.input).borderless().box_height(144.0)))
                .into_div().min_w_0().p_0().overflow_hidden())
    }
}
