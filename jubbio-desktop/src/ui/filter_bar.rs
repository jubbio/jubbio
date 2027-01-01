//! The shared filter bar (React `DiscoveryFilterBar` / Store `StoreFilterBar`): a rounded
//! `bg-surface-raised` container holding an "All" tab, the category tabs, and a search box on the
//! right that is an icon button by default and expands into a text input.
//!
//! React is the single source of truth. Discover and Store share the exact same container
//! (`relative flex items-center gap-1.5 p-1.5 rounded-2xl bg-surface-raised border
//! border-border-subtle`), the active-tab `bg-surface-inset/60` highlight, and the
//! icon → expanding-search animation. Both bars now move tabs that do not fit into a "Daha fazla"
//! (More) dropdown ([`Overflow::Dropdown`]), so the sliding pill always tracks a visible tab:
//!
//! - **Discover**: categories come from the API with a guild-count badge; the region width is
//!   measured by an embedded zero-height `canvas` and the two-pass `visibleCount` arithmetic
//!   (identical to React `DiscoveryFilterBar`) splits the tabs.
//! - **Store**: categories are a fixed list, each with a leading icon. React `StoreFilterBar`
//!   scrolls this row horizontally, but the GPUI bar deliberately uses the same dropdown so the
//!   active pill never loses the row.
//!
//! The caller owns all state and callbacks; this module only lays the bar out so Discover and Store
//! share one implementation with no behavioural drift.
use crate::theme::{alpha, Theme};
use crate::ui::icon;
use crate::ui::tab_pill as pill;
use crate::input::TextInput;
use gpui::{
    div, prelude::*, px, AnimationExt, AnyElement, App, ClickEvent, Entity, FontWeight, SharedString, Window,
};

/// React overflow constants (`DiscoveryFilterBar.tsx`).
const CATEGORY_GAP: f32 = 2.0;
const MORE_BUTTON_WIDTH: f32 = 44.0;
const CATEGORY_AVAILABLE_BUFFER: f32 = 56.0;
const SAFETY_MARGIN_PX: f32 = 24.0;
/// Bar padding and the gap between the All tab, the category region and the search box
/// (React `p-1.5 gap-1.5`).
const BAR_PAD: f32 = 6.0;
const BAR_GAP: f32 = 6.0;
/// Horizontal padding of a tab (`px-4` = 16px each side).
const TAB_PAD_X: f32 = 16.0;
/// Gap before a guild-count badge (`ml-1.5` = 6px).
const COUNT_GAP: f32 = 6.0;

/// A boxed click handler, built by the caller with `cx.listener`.
pub type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// One category tab.
pub struct FilterCategory {
    /// Stable id for the element and the active check.
    pub key: SharedString,
    pub label: SharedString,
    /// A leading icon (Store); `None` for a plain text tab (Discover).
    pub icon: Option<&'static str>,
    /// A trailing guild-count badge (Discover); `None` or `<= 0` hides it.
    pub count: Option<i64>,
    pub active: bool,
    pub on_click: OnClick,
}

/// How categories that do not fit the bar behave.
pub enum Overflow {
    /// React `DiscoveryFilterBar`: overflow tabs move into a "Daha fazla" dropdown. The caller
    /// supplies the measured region width (`region_w`, `0` until first paint), a `measure` closure
    /// that stores the width written by the embedded canvas, and a `more` builder that is handed
    /// the overflow categories and returns the dropdown trigger element.
    Dropdown {
        region_w: f32,
        measure: Box<dyn Fn(f32, &mut App) + 'static>,
        more: Box<dyn FnOnce(&[FilterCategory]) -> Option<AnyElement> + 'static>,
    },
}

/// The search box state + callbacks (React `searchExpanded`).
pub struct FilterSearch {
    pub expanded: bool,
    /// True during the reverse (wide → narrow) close animation before the input is unmounted.
    pub closing: bool,
    /// The text input entity (only read when expanded).
    pub input: Option<Entity<TextInput>>,
    pub on_open: OnClick,
    pub on_close: OnClick,
}

/// The shared filter bar. Build it with the fields, then call [`FilterBar::render`].
pub struct FilterBar {
    /// Element id prefix so Discover and Store do not collide (`discover` / `store`).
    pub id_prefix: &'static str,
    /// The "Tümü" (All) tab label.
    pub all_label: SharedString,
    pub all_active: bool,
    pub on_all: OnClick,
    pub categories: Vec<FilterCategory>,
    pub overflow: Overflow,
    pub search: FilterSearch,
}

/// Measure one tab's full pixel width (React's invisible measure children): label at 14px medium +
/// optional count at 12px, plus the `px-4` padding and a leading icon (Store) at 16px + 6px gap.
fn tab_width(window: &mut Window, label: &str, count: Option<i64>, has_icon: bool) -> f32 {
    let measure = |text: &str, size: f32| -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let shared: SharedString = SharedString::from(text.to_owned());
        let run = gpui::TextRun {
            len: shared.len(),
            font: crate::theme::inter(FontWeight::MEDIUM),
            color: Theme::text_primary().into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        f32::from(window.text_system().shape_line(shared, px(size), &[run], None).width)
    };
    let mut w = TAB_PAD_X * 2.0 + measure(label, 14.0);
    if has_icon {
        w += 16.0 + COUNT_GAP;
    }
    if let Some(c) = count.filter(|c| *c > 0) {
        w += COUNT_GAP + measure(&c.to_string(), 12.0);
    }
    w
}

/// One category/All tab element (shared by both overflow modes).
fn tab(
    id: SharedString,
    label: SharedString,
    leading_icon: Option<&'static str>,
    count: Option<i64>,
    active: bool,
    on_click: OnClick,
) -> AnyElement {
    div()
        .id(id.clone())
        .debug_selector(|| id.to_string())
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(40.0))
        .px(px(TAB_PAD_X))
        .rounded(px(12.0))
        .cursor_pointer()
        // The shared sliding pill paints the active background; the tab itself stays transparent.
        .when(!active, |b| b.hover(|style| style.bg(alpha(Theme::surface_inset(), 0.3))))
        .children(leading_icon.map(|path| {
            div().flex_none().child(icon(path, 16.0, if active { Theme::text_primary() } else { Theme::text_tertiary() }))
        }))
        .child(
            div()
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(if active { Theme::text_primary() } else { Theme::text_tertiary() })
                .child(label),
        )
        .children(count.filter(|c| *c > 0).map(|c| {
            div()
                .text_size(px(12.0))
                .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                .text_color(Theme::text_muted())
                .child(SharedString::from(c.to_string()))
        }))
        .on_click(on_click)
        .into_any_element()
}

impl FilterBar {
    /// Build the bar element.
    pub fn render(self, window: &mut Window) -> AnyElement {
        let FilterBar {
            id_prefix,
            all_label,
            all_active,
            on_all,
            categories,
            overflow,
            search,
        } = self;

        // The All tab's settled width; the pill geometry below is measured from it, because the
        // categories start after it and the bar gap.
        let all_w = tab_width(window, &all_label, None, false);
        let all_tab = tab(
            SharedString::from(format!("{id_prefix}-tab-all")),
            all_label,
            None,
            None,
            all_active,
            on_all,
        );

        // Build the categories region per overflow mode, and report the active tab's rect (relative
        // to the bar content) plus a stable key so the single sliding pill can follow it.
        let (region, active_rect, active_key): (AnyElement, Option<pill::Rect>, Option<String>) =
            match overflow {
            Overflow::Dropdown { region_w, measure, more } => {
                // React two-pass `visibleCount`: split tabs into visible + overflow against the
                // measured region width. Until the first paint has measured it show all.
                let widths: Vec<f32> = categories
                    .iter()
                    .map(|cat| tab_width(window, &cat.label, cat.count, cat.icon.is_some()))
                    .collect();
                let visible_count = if region_w <= 0.0 || categories.is_empty() {
                    categories.len()
                } else {
                    let available = region_w - CATEGORY_AVAILABLE_BUFFER - SAFETY_MARGIN_PX;
                    let mut total = 0.0;
                    let mut k = 0usize;
                    while k < categories.len() {
                        total += widths[k] + if k > 0 { CATEGORY_GAP } else { 0.0 };
                        if total > available {
                            break;
                        }
                        k += 1;
                    }
                    if k >= categories.len() {
                        categories.len()
                    } else {
                        let available_with_more = available - MORE_BUTTON_WIDTH - CATEGORY_GAP;
                        total = 0.0;
                        k = 0;
                        while k < categories.len() {
                            total += widths[k] + if k > 0 { CATEGORY_GAP } else { 0.0 };
                            if total > available_with_more {
                                break;
                            }
                            k += 1;
                        }
                        k
                    }
                };
                let split = visible_count.min(categories.len());
                let mut cats = categories;
                let overflow_cats = cats.split_off(split);
                let visible = cats;

                // Active tab position inside the region (same measured widths as the layout).
                let mut cat_x = 0.0;
                let mut cat_rect = None;
                for (cat, w) in visible.iter().zip(widths.iter()) {
                    if cat.active {
                        cat_rect = Some((cat_x, *w));
                        break;
                    }
                    cat_x += *w + CATEGORY_GAP;
                }
                let active_key = visible
                    .iter()
                    .find(|cat| cat.active)
                    .map(|cat| format!("{id_prefix}:{}", cat.key));

                let more_button = more(&overflow_cats);

                let category_tabs: Vec<AnyElement> = visible
                    .into_iter()
                    .map(|cat| {
                        tab(
                            SharedString::from(format!("{id_prefix}-tab-{}", cat.key)),
                            cat.label,
                            cat.icon,
                            cat.count,
                            cat.active,
                            cat.on_click,
                        )
                    })
                    .collect();

                // A zero-height canvas spanning the categories region: its layout bounds give the
                // region's pixel width (written via `measure` for next frame's overflow split). The
                // measurement happens in prepaint, which receives the laid-out bounds.
                let probe = gpui::canvas(
                    move |bounds, _window, cx| {
                        measure(f32::from(bounds.size.width), cx);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .w_full()
                .h(px(0.0))
                .into_any_element();

                // The probe is a child of the region div so its layout bounds equal the region's
                // width (matching the original `discover.rs` structure exactly).
                (
                    div()
                        .flex_1()
                        .min_w_0()
                        .relative()
                        .flex()
                        .items_center()
                        .justify_start()
                        .overflow_hidden()
                        .gap(px(CATEGORY_GAP))
                        .child(probe)
                        .children(category_tabs)
                        .children(more_button)
                        .into_any_element(),
                    if all_active {
                        Some((0.0, all_w))
                    } else {
                        cat_rect.map(|(x, w)| (all_w + BAR_GAP + x, w))
                    },
                    if all_active {
                        Some(format!("{id_prefix}:all"))
                    } else {
                        active_key
                    },
                )
            }
        };

        // One highlight box behind the tabs: slides (x + width) from the old active tab to the new
        // one, exactly like the friends tab strip. It is painted before the tabs, so it stays
        // behind them.
        let pill_el: Option<AnyElement> = active_rect.zip(active_key).map(|(rect, key)| {
            let base = div()
                .absolute()
                .top(px(BAR_PAD))
                .left(px(BAR_PAD + rect.0))
                .h(px(40.0))
                .w(px(rect.1))
                .rounded(px(12.0))
                // Web: the active tab is a raised highlight (white gradient + bright top edge).
                .bg(jubbio_ui::raised_active_bg())
                .child(jubbio_ui::raised_edge(12.0).active());
            match pill::target_scoped(id_prefix, &key, rect) {
                pill::Phase::Static((x, w)) => {
                    base.left(px(BAR_PAD + x)).w(px(w)).into_any_element()
                }
                pill::Phase::Animate { from, to } => base
                    .with_animation(
                        gpui::ElementId::Name(format!("filter-pill-{key}").into()),
                        gpui::Animation::new(pill::DURATION).with_easing(gpui::ease_in_out),
                        move |el, delta| {
                            let (x, w) = pill::lerp(from, to, delta);
                            el.left(px(BAR_PAD + x)).w(px(w))
                        },
                    )
                    .into_any_element(),
            }
        });

        // React: the search is a plain icon BUTTON by default; clicking it swaps in the text input
        // with an X to collapse. The expanded box animates its width (ease_out_quint 260ms, 40↔280,
        // clipped) so it slides open AND closed — see `discover.rs` for the original tuning notes.
        let search_box: AnyElement = if search.expanded {
            let closing = search.closing;
            jubbio_ui::Input::new(SharedString::from(format!("{id_prefix}-search-expanded")))
                .height(40.0).icon("icons/solar-magnifer-bold-duotone.svg")
                .when_some(search.input.clone(), |field, input| field.on_press(move |_, window, cx| input.read(cx).focus(window)))
                .children(search.input)
                .right(
                    jubbio_ui::IconButton::new(SharedString::from(format!("{id_prefix}-search-close")), "icons/lucide-x.svg")
                        .icon_size(14.0).on_click(search.on_close).into_div().size(px(24.0)),
                )
                .into_div().rounded(px(12.0)).overflow_hidden()
                .with_animation(
                    gpui::ElementId::from(if closing {
                        SharedString::from(format!("{id_prefix}-search-shrink"))
                    } else {
                        SharedString::from(format!("{id_prefix}-search-grow"))
                    }),
                    gpui::Animation::new(std::time::Duration::from_millis(260)).with_easing(gpui::ease_out_quint()),
                    move |el, delta| {
                        let w = if closing { 280.0 - (240.0 * delta) } else { 40.0 + (240.0 * delta) };
                        el.w(px(w.round()))
                    },
                )
                .into_any_element()
        } else {
            div()
                .id(SharedString::from(format!("{id_prefix}-search-open")))
                .flex_none()
                .size(px(40.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.0))
                .cursor_pointer()
                .text_color(Theme::text_tertiary())
                .hover(|s| s.text_color(Theme::text_secondary()))
                .child(icon("icons/solar-magnifer-bold-duotone.svg", 20.0, Theme::text_muted()))
                .on_click(search.on_open)
                .into_any_element()
        };

        div()
            .w_full()
            .relative()
            .flex()
            .items_center()
            .gap(px(BAR_GAP))
            .p(px(BAR_PAD))
            .rounded(px(16.0))
            .bg(Theme::surface_raised())
            .child(jubbio_ui::raised_fill(16.0))
            .children(pill_el)
            .child(all_tab)
            .child(region)
            .child(search_box)
            .child(jubbio_ui::raised_edge(16.0))
            .into_any_element()
    }
}
