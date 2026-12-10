//! `ChoiceGroup`: pick one of a few options (theme, language, clock format, …) as large tiles that show what each
//! option looks like, instead of a column of radio rows. Three looks can be tried against each other:
//!
//! * `Tiles`: a preview on top, label and hint below; a surface step and check mark the chosen tile.
//! * `Bold`: the same tiles, but the chosen one is filled with the solid accent colour.
//! * `Segmented`: one compact bar of segments with the hint of the chosen one underneath.
//!
//! The look is process wide (`ChoiceStyle::set`) so a whole settings area can be switched at once.
use crate::theme::{alpha, Theme};
use crate::icon;
use gpui::{div, prelude::*, px, AnyElement, App, ElementId, FontWeight, IntoElement, Rgba, SharedString, Window};
use std::rc::Rc;
use std::sync::atomic::{AtomicU8, Ordering};

static STYLE: AtomicU8 = AtomicU8::new(0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChoiceStyle {
    Tiles,
    Bold,
    Segmented,
}

impl ChoiceStyle {
    pub const ALL: [ChoiceStyle; 3] = [ChoiceStyle::Tiles, ChoiceStyle::Bold, ChoiceStyle::Segmented];

    pub fn current() -> Self {
        Self::ALL[(STYLE.load(Ordering::Relaxed) as usize).min(2)]
    }

    pub fn set(style: Self) {
        STYLE.store(Self::ALL.iter().position(|s| *s == style).unwrap_or(0) as u8, Ordering::Relaxed);
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "tiles" | "tile" => Some(Self::Tiles),
            "bold" => Some(Self::Bold),
            "segmented" | "segment" => Some(Self::Segmented),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Tiles => "Tiles",
            Self::Bold => "Bold",
            Self::Segmented => "Segmented",
        }
    }
}

/// The picture on top of a tile.
#[derive(Clone)]
pub enum ChoiceArt {
    Icon(&'static str),
    /// A full-colour bundled image, such as a language flag.
    Image(&'static str),
    /// A sample of the thing itself ("Aa" at the font size, "14:30").
    Sample { text: SharedString, size: f32 },
    /// A tiny app window: background, side panel, text colour.
    Swatch { base: Rgba, panel: Rgba, ink: Rgba },
    /// Two swatches side by side (follow the system).
    Split { left: [Rgba; 3], right: [Rgba; 3] },
    /// Lines of text with the given gap (message density).
    Bars { gap: f32 },
    /// The same conversation in the two message layouts.
    Messages { compact: bool, messages: [SharedString; 2] },
    /// The actual placement of navigation, rather than an unrelated icon.
    Navigation { vertical: bool },
}

#[derive(Clone)]
pub struct Choice {
    pub value: SharedString,
    pub label: SharedString,
    pub desc: SharedString,
    pub art: ChoiceArt,
}

impl Choice {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>, art: ChoiceArt) -> Self {
        Self { value: value.into(), label: label.into(), desc: SharedString::default(), art }
    }

    pub fn desc(mut self, desc: impl Into<SharedString>) -> Self {
        self.desc = desc.into();
        self
    }
}

#[derive(IntoElement)]
pub struct ChoiceGroup {
    id: SharedString,
    choices: Vec<Choice>,
    selected: SharedString,
    columns: usize,
    style: Option<ChoiceStyle>,
    compact: bool,
    list: bool,
    on_select: Option<Rc<dyn Fn(&str, &mut Window, &mut App)>>,
}

impl ChoiceGroup {
    pub fn new(id: impl Into<SharedString>, choices: Vec<Choice>, selected: impl Into<SharedString>) -> Self {
        Self { id: id.into(), choices, selected: selected.into(), columns: 3, style: None, compact: false, list: false, on_select: None }
    }

    pub fn columns(mut self, columns: usize) -> Self {
        self.columns = columns.max(1);
        self
    }

    /// Pin a group to its intended presentation without changing other settings pages.
    pub fn style(mut self, style: ChoiceStyle) -> Self {
        self.style = Some(style);
        self
    }

    /// Small illustrations for secondary preferences; theme previews stay full size.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// A compact list for named choices that do not need a large visual preview.
    pub fn list(mut self, list: bool) -> Self {
        self.list = list;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

const ART_HEIGHT: f32 = 88.0;

fn bar(width: f32, height: f32, color: Rgba) -> gpui::Div {
    div().w(gpui::relative(width)).h(px(height)).flex_shrink_0().rounded_full().bg(color)
}

/// Shared miniature conversation. Navigation previews have less vertical room than theme cards.
fn chat_art(ink: Rgba, compact: bool) -> impl IntoElement {
    let (header_top, divider_top, first_row, second_row, avatar, text_left, composer_bottom, composer_height) =
        if compact { (8.0, 18.0, 25.0, 43.0, 12.0, 18.0, 6.0, 8.0) }
        else { (10.0, 23.0, 32.0, 52.0, 14.0, 22.0, 8.0, 10.0) };

    gpui::canvas(|_, _, _| {}, move |bounds, _, window, _| {
        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        let inner_width = (width - 24.0).max(0.0);
        let text_width = (inner_width - text_left).max(0.0);
        let mut paint = |(x, y, w, h): (f32, f32, f32, f32), color, radius| {
            let rect = gpui::Bounds::new(
                bounds.origin + gpui::point(px(x), px(y)),
                gpui::size(px(w), px(h)),
            );
            window.paint_quad(gpui::fill(rect, color).corner_radii(px(radius)));
        };
        paint((12.0, header_top, inner_width * 0.4, 4.0), alpha(ink, 0.6), 2.0);
        paint((0.0, divider_top, width, 1.0), alpha(ink, 0.08), 0.0);
        for (top, fraction) in [(first_row, 0.85), (second_row, 0.65)] {
            paint((12.0, top, avatar, avatar), alpha(ink, 0.18), avatar / 2.0);
            paint((12.0 + text_left, top + 1.0, text_width * 0.3, 3.0), alpha(ink, 0.5), 1.5);
            paint((12.0 + text_left, top + 8.0, text_width * fraction, 3.0), alpha(ink, 0.24), 1.5);
        }
        let composer_top = height - composer_bottom - composer_height;
        paint((12.0, composer_top, inner_width, composer_height), alpha(ink, 0.06), 3.0);
        paint((16.0, composer_top + 3.0, 3.0, 3.0), alpha(ink, 0.2), 1.5);
    })
    .size_full()
}

fn window_art(base: Rgba, panel: Rgba, ink: Rgba) -> gpui::Div {
    div()
        .size_full()
        .flex()
        .bg(base)
        .child(
            div()
                .w(gpui::relative(0.28))
                .h_full()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .p(px(8.0))
                .bg(panel)
                .child(div().size(px(12.0)).rounded(px(4.0)).bg(alpha(ink, 0.65)))
                .child(bar(0.9, 4.0, alpha(ink, 0.55)))
                .child(bar(0.6, 4.0, alpha(ink, 0.3)))
                .child(bar(0.75, 4.0, alpha(ink, 0.3))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(chat_art(ink, false)),
        )
}

fn art_view(art: &ChoiceArt, ink: Rgba, fill: Rgba, compact: bool) -> AnyElement {
    let height = match art {
        ChoiceArt::Messages { .. } | ChoiceArt::Navigation { .. } => 112.0,
        _ if compact => 48.0,
        _ => ART_HEIGHT,
    };
    let frame = div().w_full().h(px(height)).mb(px(12.0)).rounded(px(8.0)).overflow_hidden().flex().items_center().justify_center();
    match art {
        ChoiceArt::Icon(path) => frame.bg(fill).child(icon(path, 28.0, ink)).into_any_element(),
        ChoiceArt::Image(path) => frame.child(gpui::img(*path).size(px(32.0)).object_fit(gpui::ObjectFit::Contain)).into_any_element(),
        ChoiceArt::Sample { text, size } => frame
            .bg(fill)
            .text_size(px(*size))
            .line_height(px(*size + 4.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(ink)
            .child(text.clone())
            .into_any_element(),
        ChoiceArt::Swatch { base, panel, ink } => frame.child(window_art(*base, *panel, *ink)).into_any_element(),
        ChoiceArt::Split { left, right } => frame
            .child(div().w_1_2().h_full().child(window_art(left[0], left[1], left[2])))
            .child(div().w_1_2().h_full().child(window_art(right[0], right[1], right[2])))
            .into_any_element(),
        ChoiceArt::Bars { gap } => frame
            .bg(fill)
            .child(
                div()
                    .w_full()
                    .px(px(16.0))
                    .flex()
                    .flex_col()
                    .gap(px(*gap))
                    .child(bar(0.8, 5.0, alpha(ink, 0.8)))
                    .child(bar(0.55, 4.0, alpha(ink, 0.45)))
                    .child(bar(0.7, 5.0, alpha(ink, 0.8)))
                    .child(bar(0.45, 4.0, alpha(ink, 0.45))),
            )
            .into_any_element(),
        ChoiceArt::Messages { compact, messages } => {
            let mut conversation = div().size_full().p(px(12.0)).flex().flex_col()
                .gap(px(if *compact { 4.0 } else { 12.0 }));
            for (index, message) in messages.iter().enumerate() {
                let author = ["Deniz", "Ece"][index];
                let name = div().text_color(ink).font(crate::theme::inter(FontWeight::SEMIBOLD)).child(author);
                let body = div().min_w_0().truncate().text_color(alpha(ink, 0.8)).child(message.clone());
                let row = div().w_full().flex_shrink_0().flex().gap(px(8.0)).text_size(px(11.0)).line_height(px(16.0));
                conversation = conversation.child(if *compact {
                    row.items_center().h(px(20.0)).child(name).child(body)
                } else {
                    row.items_start().h(px(36.0))
                        .child(div().size(px(28.0)).flex_shrink_0().rounded_full()
                            .bg(Theme::surface_overlay()).flex().items_center().justify_center()
                            .text_color(ink).child(if index == 0 { "D" } else { "E" }))
                        .child(div().flex_1().min_w_0().flex().flex_col().gap(px(2.0))
                            .child(div().flex().items_center().gap(px(8.0)).child(name)
                                .child(div().text_size(px(9.0)).text_color(Theme::text_muted()).child(if index == 0 { "10:42" } else { "10:43" })))
                            .child(body))
                });
            }
            frame.bg(Theme::surface_raised()).child(conversation).into_any_element()
        }
        ChoiceArt::Navigation { vertical } => {
            let rail = div().absolute().flex().items_center().justify_center().gap(px(8.0))
                .bg(Theme::surface_overlay())
                .when(*vertical, |rail| rail.top(px(16.0)).bottom_0().left_0().w(px(28.0)).flex_col())
                .when(!*vertical, |rail| rail.bottom_0().left_0().right_0().h(px(24.0)))
                .children(["icons/solar-chat-round-bold-duotone.svg", "icons/solar-settings-bold.svg"].into_iter().enumerate().map(|(index, path)| {
                    icon(path, 12.0, if index == 0 { Theme::accent_primary_text() } else { ink })
                }));
            let content = div().absolute().top(px(16.0)).right_0().flex()
                .when(*vertical, |content| content.left(px(28.0)).bottom_0())
                .when(!*vertical, |content| content.left_0().bottom(px(24.0)))
                .child(div().w(gpui::relative(0.24)).h_full().relative()
                    .bg(Theme::surface_raised())
                    .children([(10.0, 0.85), (20.0, 0.65), (28.0, 0.75)].into_iter().map(|(top, width)| {
                        div().absolute().top(px(top)).left(px(8.0)).right(px(8.0)).h(px(3.0))
                            .child(bar(width, 3.0, alpha(ink, 0.3)))
                    })))
                .child(div().flex_1().min_w_0().h_full().child(chat_art(ink, true)));
            frame.bg(Theme::surface_base()).child(
                div().size_full().relative()
                    .child(div().absolute().top_0().left_0().right_0().h(px(16.0)).px(px(8.0)).flex().items_center().gap(px(4.0))
                        .bg(Theme::surface_raised())
                        .children((0..3).map(|_| div().size(px(3.0)).rounded_full().bg(alpha(ink, 0.25)))))
                    .child(content)
                    .child(rail)
            ).into_any_element()
        }
    }
}

impl RenderOnce for ChoiceGroup {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let style = self.style.unwrap_or_else(ChoiceStyle::current);
        let on_select = self.on_select;
        let pick = move |value: SharedString| {
            let on_select = on_select.clone();
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(handler) = &on_select {
                    handler(&value, window, cx);
                }
            }
        };

        if self.list {
            let mut list = div().w_full().flex().flex_col().rounded(px(12.0))
                .border_1().border_color(Theme::border_default()).bg(Theme::surface_raised()).overflow_hidden();
            for (index, choice) in self.choices.iter().enumerate() {
                let active = choice.value == self.selected;
                if index > 0 {
                    list = list.child(div().h(px(1.0)).flex_shrink_0().bg(Theme::border_default()));
                }
                let badge = div().size(px(36.0)).flex_shrink_0().rounded(px(8.0))
                    .flex().items_center().justify_center()
                    .when(!matches!(&choice.art, ChoiceArt::Image(_)), |badge| badge.bg(Theme::surface_inset()))
                    .text_color(Theme::text_secondary()).text_size(px(12.0)).font(crate::theme::inter(FontWeight::MEDIUM));
                let badge = match &choice.art {
                    ChoiceArt::Sample { text, .. } => badge.child(text.clone()),
                    ChoiceArt::Icon(path) => badge.child(icon(path, 18.0, Theme::text_secondary())),
                    ChoiceArt::Image(path) => badge.child(gpui::img(*path).size(px(28.0)).object_fit(gpui::ObjectFit::Contain)),
                    _ => badge,
                };
                list = list.child(div()
                    .id(ElementId::Name(SharedString::from(format!("{}-{}", self.id, choice.value))))
                    .w_full().min_h(px(64.0)).px(px(16.0)).py(px(12.0))
                    .flex().items_center().gap(px(12.0)).cursor_pointer()
                    .when(active, |row| row.bg(Theme::surface_overlay()))
                    .when(!active, |row| row.hover(|style| style.bg(Theme::interactive_hover())))
                    .on_click(pick(choice.value.clone()))
                    .child(badge)
                    .child(div().flex_1().min_w_0().flex().flex_col().gap(px(4.0))
                        .child(div().text_size(px(14.0)).line_height(px(20.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_primary()).child(choice.label.clone()))
                        .children((!choice.desc.is_empty()).then(|| div().text_size(px(12.0)).line_height(px(16.0))
                            .text_color(Theme::text_muted()).child(choice.desc.clone()))))
                    .child(div().size(px(16.0)).flex_shrink_0()
                        .children(active.then(|| icon("icons/lucide-check.svg", 16.0, Theme::accent_primary_text())))));
            }
            return list.into_any_element();
        }

        if style == ChoiceStyle::Segmented {
            let desc = self.choices.iter().find(|c| c.value == self.selected).map(|c| c.desc.clone()).unwrap_or_default();
            let mut track = div()
                .relative()
                .flex()
                .gap(px(4.0))
                .p(px(4.0))
                .rounded(px(12.0))
                .bg(Theme::surface_inset())
                .child(crate::raised::raised_fill(12.0));
            for choice in &self.choices {
                let active = choice.value == self.selected;
                let ink = if active { Theme::text_primary() } else { Theme::text_tertiary() };
                let icon_path = match &choice.art {
                    ChoiceArt::Icon(path) => Some(*path),
                    _ => None,
                };
                track = track.child(
                    div()
                        .id(ElementId::Name(SharedString::from(format!("{}-{}", self.id, choice.value))))
                        .flex_1()
                        .min_w_0()
                        .h(px(38.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .rounded(px(9.0))
                        .cursor_pointer()
                        .text_size(px(14.0))
                        .font(crate::theme::inter(if active { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }))
                        .text_color(ink)
                        .relative()
                        .when(active, |segment| segment.bg(crate::raised::raised_active_bg()))
                        .when(!active, |segment| {
                            segment.hover(|style| style.bg(Theme::interactive_hover()).text_color(Theme::text_secondary()))
                        })
                        .on_click(pick(choice.value.clone()))
                        .children(icon_path.map(|path| icon(path, 16.0, ink)))
                        .child(div().truncate().child(choice.label.clone()))
                        .when(active, |segment| segment.child(crate::raised::raised_edge(9.0).active())),
                );
            }
            return div()
                .flex()
                .flex_col()
                .child(track.child(crate::raised::raised_edge(12.0)))
                .children((!desc.is_empty()).then(|| {
                    div().mt(px(10.0)).px(px(4.0)).text_size(px(12.0)).line_height(px(18.0)).text_color(Theme::text_muted()).child(desc)
                }))
                .into_any_element();
        }

        let bold = style == ChoiceStyle::Bold;
        let columns = u16::try_from(self.columns).unwrap_or(u16::MAX);
        let mut rows = div().w_full().grid().grid_cols(columns).gap(px(12.0));
        for choice in &self.choices {
            let active = choice.value == self.selected;
            let filled = bold && active;
            let label_ink = if filled { Theme::text_on_accent() } else if active { Theme::text_primary() } else { Theme::text_secondary() };
            let desc_ink = if filled { alpha(Theme::text_on_accent(), 0.78) } else { Theme::text_muted() };
            let art_ink = if filled { Theme::text_on_accent() } else { Theme::text_secondary() };
            let art_fill = if filled { alpha(crate::theme::tw::black(), 0.16) } else { Theme::surface_inset() };
            rows = rows.child(
                div()
                    .id(ElementId::Name(SharedString::from(format!("{}-{}", self.id, choice.value))))
                    .relative()
                    .min_w_0()
                    .block()
                    .p(px(12.0))
                    .rounded(px(12.0))
                    .border_1()
                    .cursor_pointer()
                    .when(filled, |tile| tile.bg(Theme::accent_primary()).border_color(Theme::border_default()))
                    .when(!filled && active, |tile| tile.bg(Theme::surface_overlay()).border_color(Theme::border_default()))
                    .when(!active, |tile| {
                        tile.bg(alpha(Theme::surface_overlay(), 0.4))
                            .border_color(Theme::border_default())
                            .hover(|style| style.bg(Theme::interactive_hover()).border_color(Theme::border_strong()))
                    })
                    .on_click(pick(choice.value.clone()))
                    .child(art_view(&choice.art, art_ink, art_fill, self.compact))
                    .child(
                        div()
                            .px(px(2.0))
                            .pb(px(2.0))
                            .child(
                                div().flex().items_center().justify_between().gap(px(8.0))
                                .child(div()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(label_ink)
                                    .child(choice.label.clone()))
                                .children(active.then(|| icon("icons/lucide-check.svg", 16.0, if filled { Theme::text_on_accent() } else { Theme::accent_primary_text() }))),
                            )
                            .children((!choice.desc.is_empty()).then(|| {
                                div().mt(px(4.0)).text_size(px(12.0)).line_height(px(18.0)).text_color(desc_ink).child(choice.desc.clone())
                            })),
                    ),
            );
        }
        rows.into_any_element()
    }
}

/// A row of chips that switches the process-wide [`ChoiceStyle`] (debug builds only use it).
pub fn style_switcher(id: &'static str, on_change: impl Fn(&mut Window, &mut App) + 'static) -> impl IntoElement {
    let on_change = Rc::new(on_change);
    let current = ChoiceStyle::current();
    let mut row = div().flex().items_center().gap(px(6.0));
    for style in ChoiceStyle::ALL {
        let on_change = on_change.clone();
        let active = style == current;
        row = row.child(
            div()
                .id(ElementId::Name(SharedString::from(format!("{id}-{}", style.name()))))
                .px(px(10.0))
                .h(px(24.0))
                .flex()
                .items_center()
                .rounded_full()
                .border_1()
                .border_color(if active { Theme::accent_primary() } else { Theme::border_default() })
                .when(active, |chip| chip.bg(Theme::accent_subtle()))
                .text_size(px(11.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(if active { Theme::accent_primary_text() } else { Theme::text_tertiary() })
                .cursor_pointer()
                .on_click(move |_, window, cx| {
                    ChoiceStyle::set(style);
                    on_change(window, cx);
                })
                .child(style.name()),
        );
    }
    row
}

/// The picture of a `Navigation` / `Messages` choice on its own (the web's layout and density previews), 112px tall.
pub fn choice_preview(art: &ChoiceArt) -> AnyElement {
    div().w_full().h(px(112.0)).overflow_hidden().child(art_view(art, Theme::text_secondary(), Theme::surface_inset(), false)).into_any_element()
}
