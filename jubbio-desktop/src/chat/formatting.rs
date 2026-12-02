use crate::{home::HomeView, i18n::tr, theme::{alpha, Theme}, ui::tooltip::SimpleTooltip};
use gpui::{div, prelude::*, px, AnyElement, Context};

struct Format {
    label: &'static str,
    icon: Option<&'static str>,
    symbol: &'static str,
    prefix: &'static str,
    suffix: &'static str,
}

const FORMATS: [Format; 11] = [
    Format { label: "chat.boldLabel", icon: Some("icons/format-bold.svg"), symbol: "B", prefix: "**", suffix: "**" },
    Format { label: "chat.italicLabel", icon: Some("icons/format-italic.svg"), symbol: "I", prefix: "*", suffix: "*" },
    Format { label: "chat.underlineLabel", icon: Some("icons/format-underline.svg"), symbol: "U", prefix: "__", suffix: "__" },
    Format { label: "chat.strikethroughLabel", icon: Some("icons/format-strikethrough.svg"), symbol: "S", prefix: "~~", suffix: "~~" },
    Format { label: "chat.spoilerLabel", icon: Some("icons/format-spoiler.svg"), symbol: "||", prefix: "||", suffix: "||" },
    Format { label: "chat.headerLabel", icon: None, symbol: "H", prefix: "# ", suffix: "" },
    Format { label: "chat.subtextLabel", icon: None, symbol: "-#", prefix: "-# ", suffix: "" },
    Format { label: "chat.quoteLabel", icon: Some("icons/format-quote.svg"), symbol: ">", prefix: "> ", suffix: "" },
    Format { label: "chat.blockquoteLabel", icon: Some("icons/format-blockquote.svg"), symbol: ">>>", prefix: ">>> ", suffix: "" },
    Format { label: "chat.inlineCodeLabel", icon: None, symbol: "{}", prefix: "`", suffix: "`" },
    Format { label: "chat.codeBlockLabel", icon: Some("icons/format-codeblock.svg"), symbol: "```", prefix: "```\n", suffix: "\n```" },
];

impl HomeView {
    pub(super) fn composer_formatting_toolbar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.composer.read(cx).has_selection() { return None; }
        let toolbar = div().id("composer-formatting").overflow_x_scroll().w_full()
            .flex().items_center().gap(px(2.0)).px(px(8.0)).py(px(4.0))
            .border_b_1().border_color(alpha(Theme::border_default(), 0.5))
            .children(FORMATS.iter().enumerate().map(|(index, format)| {
                let label = tr(format.label).split(" (").next().unwrap_or_default();
                let prefix = format.prefix;
                let suffix = format.suffix;
                let icon = format.icon;
                let symbol = format.symbol;
                let button = div().id(("composer-format", index)).flex_none()
                    .size(px(28.0)).flex().items_center().justify_center()
                    .rounded(px(4.0)).cursor_pointer().text_color(Theme::text_tertiary())
                    .hover(|style| style.bg(alpha(Theme::surface_inset(), 0.8)).text_color(Theme::text_primary()))
                    .simple_tooltip_at(format!("composer-format-{index}"), [label], crate::ui::tooltip::Side::Top)
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.composer.update(cx, |input, cx| input.format_selection(prefix, suffix, window, cx));
                        cx.notify();
                    }))
                    .child(match icon {
                        Some(path) => crate::ui::icon(path, 16.0, Theme::text_tertiary()).into_any_element(),
                        None => div()
                            .text_size(px(if symbol == "-#" { 10.0 } else { 12.0 }))
                            .font(crate::theme::inter(gpui::FontWeight::BOLD))
                            .child(symbol)
                            .into_any_element(),
                    });
                let separator = matches!(index, 4 | 8).then(|| {
                    div().w(px(1.0)).h(px(16.0)).mx(px(2.0)).bg(Theme::border_default())
                });
                div().flex().items_center().gap(px(2.0)).child(button).children(separator)
            }));
        Some(toolbar.into_any_element())
    }
}
