//! Release notes (web `changelog/ChangelogTimeline.tsx` and the list of `WhatsNewSettings.tsx`).
//!
//! [`ReleaseTimeline`] draws one release: title and date, intro paragraphs, one media block, then the
//! items grouped by kind (feature, improvement, fix) with a badge on the left, a dot on a continuous
//! line and the text on the right. [`ReleaseList`] is the release history's navigation, a heading per
//! month. Both take plain data; the host supplies texts (already translated), media and callbacks.
//!
//! ```ignore
//! ReleaseTimeline::new("Jubbio 7", "30 Kas 2026")
//!     .labels(ReleaseLabels { feature: "Yeni".into(), improvement: "İyileştirildi".into(), fix: "Düzeltildi".into() })
//!     .item(ReleaseItem::new(ReleaseKind::Feature, "Polls"))
//! ```
use crate::theme::{alpha, inter, tw, Theme};
use gpui::{div, prelude::*, px, AnyElement, App, ElementId, FontWeight, Rgba, SharedString, Window};
use std::rc::Rc;

/// Height of the media block (the web's `aspect-[2/1]` at the release notes dialog's content width).
pub const RELEASE_MEDIA_HEIGHT: f32 = 296.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseKind {
    Feature,
    Improvement,
    Fix,
}

impl ReleaseKind {
    /// Timeline order (`CHANGELOG_GROUPS`).
    pub const ORDER: [ReleaseKind; 3] = [ReleaseKind::Feature, ReleaseKind::Improvement, ReleaseKind::Fix];

    /// `groupStyle`: badge fill, badge ink, dot colour.
    fn style(self) -> (Rgba, Rgba, Rgba) {
        match self {
            ReleaseKind::Feature => (Theme::accent_subtle(), Theme::accent_primary_text(), Theme::accent_primary()),
            ReleaseKind::Improvement => (alpha(tw::sky_500(), 0.15), tw::sky_400(), tw::sky_400()),
            ReleaseKind::Fix => (alpha(tw::orange_500(), 0.15), tw::orange_400(), tw::orange_400()),
        }
    }
}

#[derive(Clone)]
pub struct ReleaseItem {
    pub kind: ReleaseKind,
    pub title: SharedString,
    pub description: Option<SharedString>,
}

impl ReleaseItem {
    pub fn new(kind: ReleaseKind, title: impl Into<SharedString>) -> Self {
        Self { kind, title: title.into(), description: None }
    }

    pub fn description(mut self, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.description = (!text.is_empty()).then_some(text);
        self
    }
}

/// The group badges (`changelog.new` / `improved` / `fixed`).
#[derive(Clone)]
pub struct ReleaseLabels {
    pub feature: SharedString,
    pub improvement: SharedString,
    pub fix: SharedString,
}

impl Default for ReleaseLabels {
    fn default() -> Self {
        Self { feature: "New".into(), improvement: "Improved".into(), fix: "Fixed".into() }
    }
}

impl ReleaseLabels {
    fn get(&self, kind: ReleaseKind) -> SharedString {
        match kind {
            ReleaseKind::Feature => self.feature.clone(),
            ReleaseKind::Improvement => self.improvement.clone(),
            ReleaseKind::Fix => self.fix.clone(),
        }
    }
}

fn text(size: f32, line: f32, color: Rgba, weight: FontWeight, content: impl Into<SharedString>) -> gpui::Div {
    div().text_size(px(size)).line_height(px(line)).font(inter(weight)).text_color(color).child(content.into())
}

#[derive(IntoElement)]
pub struct ReleaseTimeline {
    title: SharedString,
    date: SharedString,
    subtitle: Option<SharedString>,
    intro: Vec<(SharedString, SharedString)>,
    media: Option<AnyElement>,
    items: Vec<ReleaseItem>,
    labels: ReleaseLabels,
}

impl ReleaseTimeline {
    pub fn new(title: impl Into<SharedString>, date: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            date: date.into(),
            subtitle: None,
            intro: Vec::new(),
            media: None,
            items: Vec::new(),
            labels: ReleaseLabels::default(),
        }
    }

    pub fn subtitle(mut self, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.subtitle = (!text.is_empty()).then_some(text);
        self
    }

    /// An intro paragraph (a `hero` slide): its title and text, either may be empty.
    pub fn intro(mut self, title: impl Into<SharedString>, text: impl Into<SharedString>) -> Self {
        self.intro.push((title.into(), text.into()));
        self
    }

    /// The release's one media block (a picture or a video surface); it fills a rounded frame.
    pub fn media(mut self, media: impl IntoElement) -> Self {
        self.media = Some(media.into_any_element());
        self
    }

    pub fn item(mut self, item: ReleaseItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = ReleaseItem>) -> Self {
        self.items.extend(items);
        self
    }

    pub fn labels(mut self, labels: ReleaseLabels) -> Self {
        self.labels = labels;
        self
    }
}

/// The items in timeline order, empty kinds left out (`changelogGroups`).
pub fn release_groups(items: &[ReleaseItem]) -> Vec<(ReleaseKind, Vec<&ReleaseItem>)> {
    ReleaseKind::ORDER
        .iter()
        .map(|kind| (*kind, items.iter().filter(|item| item.kind == *kind).collect::<Vec<_>>()))
        .filter(|(_, items)| !items.is_empty())
        .collect()
}

impl RenderOnce for ReleaseTimeline {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut column = div().w_full().flex().flex_col().child(
            div()
                .flex()
                .flex_wrap()
                .items_baseline()
                .gap(px(12.0))
                .child(text(16.0, 24.0, Theme::text_primary(), FontWeight::BOLD, self.title))
                .child(text(14.0, 20.0, Theme::text_tertiary(), FontWeight::NORMAL, self.date)),
        );
        if let Some(subtitle) = self.subtitle {
            column = column.child(text(13.0, 21.0, Theme::text_tertiary(), FontWeight::NORMAL, subtitle).mt(px(4.0)));
        }
        for (title, body) in self.intro {
            let mut intro = div().mt(px(12.0)).flex().flex_col();
            if !title.is_empty() {
                intro = intro.child(text(14.0, 20.0, Theme::text_primary(), FontWeight::SEMIBOLD, title));
            }
            if !body.is_empty() {
                intro = intro.child(text(13.0, 21.0, Theme::text_secondary(), FontWeight::NORMAL, body).mt(px(4.0)));
            }
            column = column.child(intro);
        }
        if let Some(media) = self.media {
            column = column.child(
                div()
                    .relative()
                    .mt(px(16.0))
                    // no percentage width: the column stretches it, which also holds inside a scrolling body
                    .h(px(RELEASE_MEDIA_HEIGHT))
                    .overflow_hidden()
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .bg(Theme::surface_overlay())
                    // a definite box: a percentage size inside the frame can resolve to the content size
                    // when the timeline sits in a scrolling dialog body
                    .child(div().absolute().inset_0().child(media)),
            );
        }

        let groups = release_groups(&self.items);
        let total: usize = groups.iter().map(|(_, items)| items.len()).sum();
        if total > 0 {
            let mut rows = div().mt(px(20.0)).flex().flex_col();
            let mut position = 0;
            for (kind, items) in &groups {
                let (fill, ink, dot) = kind.style();
                for (i, item) in items.iter().enumerate() {
                    let (first, last) = (position == 0, position + 1 == total);
                    position += 1;
                    // a flex cell, so the pill keeps its text width instead of filling the column
                    let badge = div().w(px(104.0)).flex_none().flex().items_start().pt(px(1.0)).when(i == 0, |cell| {
                        cell.child(
                            div()
                                .flex()
                                .px(px(8.0))
                                .py(px(2.0))
                                .rounded_full()
                                .bg(fill)
                                .text_size(px(11.0))
                                .line_height(px(16.0))
                                .font(inter(FontWeight::SEMIBOLD))
                                .text_color(ink)
                                .child(self.labels.get(*kind)),
                        )
                    });
                    // one continuous line: from the first dot to the last one
                    let rail = div()
                        .relative()
                        .w(px(20.0))
                        .flex_none()
                        .when(!(first && last), |cell| {
                            cell.child(
                                div()
                                    .absolute()
                                    .left(px(9.5))
                                    .w(px(1.0))
                                    .bg(Theme::border_default())
                                    .top(px(if first { 10.0 } else { 0.0 }))
                                    .when(last, |line| line.h(px(10.0)))
                                    .when(!last, |line| line.bottom_0()),
                            )
                        })
                        .child(div().absolute().left(px(7.0)).top(px(7.0)).size(px(6.0)).rounded_full().bg(dot));
                    let mut body = div()
                        .flex_1()
                        .min_w_0()
                        .when(!last, |cell| cell.pb(px(16.0)))
                        .child(text(14.0, 20.0, Theme::text_primary(), FontWeight::NORMAL, item.title.clone()));
                    if let Some(description) = item.description.clone().filter(|d| *d != item.title) {
                        body = body.child(text(13.0, 21.0, Theme::text_tertiary(), FontWeight::NORMAL, description).mt(px(4.0)));
                    }
                    rows = rows.child(div().flex().gap(px(12.0)).child(badge).child(rail).child(body));
                }
            }
            column = column.child(rows);
        }
        column
    }
}

/// One row of [`ReleaseList`].
#[derive(Clone)]
pub struct ReleaseRow {
    /// Unique id of the release (its version).
    pub id: i64,
    pub title: SharedString,
    /// The month heading this row belongs under ("Kasım 2026").
    pub month: SharedString,
}

type SelectHandler = Rc<dyn Fn(&i64, &mut Window, &mut App)>;
type MoreHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The release history's navigation: a heading per month, the selected release highlighted, and an
/// optional "older versions" link at the end.
#[derive(IntoElement)]
pub struct ReleaseList {
    id: ElementId,
    rows: Vec<ReleaseRow>,
    selected: Option<i64>,
    on_select: Option<SelectHandler>,
    more: Option<(SharedString, bool, MoreHandler)>,
}

impl ReleaseList {
    pub fn new(id: impl Into<ElementId>, rows: Vec<ReleaseRow>) -> Self {
        Self { id: id.into(), rows, selected: None, on_select: None, more: None }
    }

    pub fn selected(mut self, id: Option<i64>) -> Self {
        self.selected = id;
        self
    }

    pub fn on_select(mut self, handler: impl Fn(&i64, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }

    /// The "older versions" link; `busy` dims it while the next page loads.
    pub fn more(mut self, label: impl Into<SharedString>, busy: bool, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.more = Some((label.into(), busy, Rc::new(handler)));
        self
    }
}

impl RenderOnce for ReleaseList {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut nav = div().id(self.id).w(px(176.0)).flex_none().flex().flex_col().gap(px(2.0));
        let mut month: Option<SharedString> = None;
        for row in self.rows {
            if month.as_ref() != Some(&row.month) {
                nav = nav.child(
                    div()
                        .px(px(12.0))
                        .pt(px(if month.is_none() { 0.0 } else { 12.0 }))
                        .pb(px(4.0))
                        .text_size(px(12.0))
                        .font(inter(FontWeight::SEMIBOLD))
                        .text_color(Theme::text_muted())
                        .child(row.month.clone()),
                );
                month = Some(row.month.clone());
            }
            let active = self.selected == Some(row.id);
            let handler = self.on_select.clone();
            let id = row.id;
            nav = nav.child(
                div()
                    .id(SharedString::from(format!("release-row-{id}")))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .text_size(px(14.0))
                    .truncate()
                    .when(active, |b| {
                        b.bg(Theme::surface_overlay()).font(inter(FontWeight::SEMIBOLD)).text_color(Theme::text_primary())
                    })
                    .when(!active, |b| {
                        b.text_color(Theme::text_secondary())
                            .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)).text_color(Theme::text_primary()))
                    })
                    .child(row.title)
                    .on_click(move |_, window, cx| {
                        if let Some(handler) = &handler {
                            handler(&id, window, cx);
                        }
                    }),
            );
        }
        if let Some((label, busy, handler)) = self.more {
            nav = nav.child(
                div()
                    .id("release-more")
                    .mt(px(8.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .text_size(px(14.0))
                    .text_color(Theme::text_link())
                    .when(busy, |b| b.opacity(0.5))
                    .when(!busy, |b| {
                        b.cursor_pointer().hover(|s| s.underline()).on_click(move |_, window, cx| handler(window, cx))
                    })
                    .child(label),
            );
        }
        nav
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_follow_feature_improvement_fix_and_skip_empty_kinds() {
        let items = vec![
            ReleaseItem::new(ReleaseKind::Fix, "crash"),
            ReleaseItem::new(ReleaseKind::Feature, "polls"),
            ReleaseItem::new(ReleaseKind::Feature, "forwarding"),
        ];
        let groups = release_groups(&items);
        let shape: Vec<(ReleaseKind, Vec<&str>)> =
            groups.iter().map(|(kind, items)| (*kind, items.iter().map(|i| i.title.as_ref()).collect())).collect();
        assert_eq!(
            shape,
            vec![(ReleaseKind::Feature, vec!["polls", "forwarding"]), (ReleaseKind::Fix, vec!["crash"])]
        );
    }
}
