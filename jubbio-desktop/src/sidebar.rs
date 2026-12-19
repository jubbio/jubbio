//! React HomeSidebar: shared scroll, navigation, recommendations and conversation list.
mod state;
mod suggestions;
pub(crate) use state::{CachedSidebar, State};
use crate::home::HomeView;
use crate::theme::{alpha, Theme};
use crate::ui::{icon, Side, SimpleTooltip};
use gpui::{
    div, img, prelude::*, px, relative, AnyElement, App, ClickEvent, Context, ElementId, FontWeight, SharedString,
    Window,
};

struct NavButton {
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    active_icon: &'static str,
    active: bool,
    /// The icon keeps its own colours (Nexus), the label is accent coloured.
    original_colors: bool,
    external: bool,
    trailing: Option<AnyElement>,
}

fn nav_button(spec: NavButton, on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> AnyElement {
    let NavButton {
        id,
        label,
        icon: path,
        active_icon,
        active,
        original_colors,
        external,
        trailing,
    } = spec;
    let group: &'static str = id;
    let text = if active {
        Theme::text_primary()
    } else if original_colors {
        Theme::accent_primary_text()
    } else {
        Theme::text_tertiary()
    };
    let k = 1.0_f32;
    crate::ui::Button::frame(ElementId::Name(id.into())).justify_start()
        .group(group)
        .h(px(40.0 * k))
        .w(relative(k))
        .mx(relative((1.0 - k) / 2.0))
        .my(px(20.0 * (1.0 - k)))
        .flex_none()
        .px(px(12.0 * k))
        .flex()
        .items_center()
        .gap(px(12.0 * k))
        .rounded(px(4.0 * k))
        .cursor_pointer()
        .when(active, |b| b.bg(Theme::surface_overlay()))
        .when(!active, |b| b.hover(|s| s.bg(Theme::surface_overlay())))
        .on_click(on_click)
        .child(if original_colors {
            div()
                .size(px(20.0 * k))
                .flex_none()
                .overflow_hidden()
                .rounded_full()
                .opacity(if active { 1.0 } else { 0.7 })
                .child(img(path).size(px(20.0 * k)))
                .group_hover(group, |s| s.opacity(1.0))
                .into_any_element()
        } else if active {
            icon(active_icon, 20.0 * k, Theme::text_primary()).into_any_element()
        } else {
            crate::title_bar::hover_icon(path, 20.0 * k, Theme::text_muted(), Theme::text_secondary(), group)
                .into_any_element()
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(14.0 * k))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(text)
                .when(!active && !original_colors, |t| {
                    t.group_hover(group, |s| s.text_color(Theme::text_secondary()))
                })
                .child(SharedString::from(label)),
        )
        .children(trailing)
        .when(external, |b| {
            b.simple_tooltip_at(
                format!("{id}-tip"),
                [format!("{label} · {}", crate::i18n::tr("linkDialog.newTabHint"))],
                Side::Right,
            )
        })
        .into_any_element()
}

impl HomeView {
    /// The fixed Jubbio wordmark at the very top of the home sidebar. React keeps ONLY this header
    /// pinned (`HomeSidebar.tsx`: "Header - Fixed"); everything below it scrolls together.
    pub fn sidebar_wordmark(&self) -> AnyElement {
        div()
            .h(px(56.0))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .border_b_1()
            .border_color(Theme::border_subtle())
            .child(jubbio_ui::jubbio_wordmark())
            .into_any_element()
    }

    /// The search box, navigation buttons (Home/Friends/Tasks/Feed/Nexus) and the "Messages"
    /// section title. React places these inside the SAME scrollable area as the DM cards
    /// (`HomeSidebar.tsx`: "Scrollable Content"), so they scroll away with the list rather than
    /// staying pinned. This is item 0 of the sidebar's virtualized `list`.
    pub fn sidebar_nav(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if !self.startup_shell() {
            self.ensure_sidebar_data(cx);
        }
        let pending = self.display_stores().incoming_requests.len();
        let nav_width = self.panel_width(self.viewport_w, self.nav_vertical(), false) - if self.nav_vertical() { 72.0 } else { 0.0 } - 24.0;
        let tasks_indicator = self.sidebar_new_tasks() && nav_width > 135.0;
        let route = self.active_route();
        let tasks_active = route == crate::navigation::Route::Tasks;
        let feed_active = route == crate::navigation::Route::Feed;
        let friends_active = route == crate::navigation::Route::Friends;

        // FindOrStartChatDropdown trigger: opens the start-chat dialog (`start_chat.rs`).
        let search = div()
            .id("sidebar-search")
            .h(px(40.0))
            .w_full()
            .flex_none()
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            // Same corner as the Friends nav button below it (`nav_button`: 4 px).
            .rounded(px(4.0))
            .bg(Theme::surface_overlay())
            .cursor_pointer()
            .on_click(cx.listener(|this, _, window, cx| this.open_start_chat(window, cx)))
            .child(icon("icons/solar-magnifer-bold-duotone.svg", 20.0, Theme::text_muted()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(14.0))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(crate::i18n::tr("sidebar.searchOrStartChat"))),
            );

        let home = nav_button(
            NavButton {
                id: "nav-home",
                label: crate::i18n::tr("nav.home"),
                icon: "icons/solar-home-2-bold-duotone.svg",
                active_icon: "icons/solar-home-2-bold.svg",
                active: route == crate::navigation::Route::Home,
                original_colors: false,
                external: false,
                trailing: None,
            },
            cx.listener(|this, _, _, cx| this.open_home_by_user(cx)),
        );
        let friends = nav_button(
            NavButton {
                id: "nav-friends",
                label: crate::i18n::tr("nav.friends"),
                icon: "icons/solar-users-group-rounded-bold-duotone.svg",
                active_icon: "icons/solar-users-group-rounded-bold.svg",
                active: friends_active,
                original_colors: false,
                external: false,
                trailing: (pending > 0).then(|| nav_badge(pending)),
            },
            cx.listener(|this, _, _, cx| this.select_by_user(None, cx)),
        );
        let friends = if let Some(probe) = self.tour_probe(crate::app_tour::Target::Friends) {
            div().relative().w_full().child(friends).child(probe).into_any_element()
        } else {
            friends
        };
        let tasks = nav_button(
            NavButton {
                id: "nav-tasks",
                label: crate::i18n::tr("nav.tasks"),
                icon: "icons/solar-checklist-minimalistic-bold-duotone.svg",
                active_icon: "icons/solar-checklist-minimalistic-bold-duotone.svg",
                active: tasks_active,
                original_colors: false,
                external: false,
                trailing: tasks_indicator.then(|| task_indicator(nav_width > 210.0)),
            },
            cx.listener(|this, _, _, cx| this.open_tasks_by_user(cx)),
        );
        let feed = nav_button(
            NavButton {
                id: "nav-feed",
                label: crate::i18n::tr("nav.feed"),
                icon: "icons/solar-clapperboard-play-bold-duotone.svg",
                active_icon: "icons/solar-clapperboard-play-bold.svg",
                active: feed_active,
                original_colors: false,
                external: false,
                trailing: None,
            },
            cx.listener(|this, _, _, cx| this.open_feed_by_user(cx)),
        );
        // Keşfet (Discover) is NOT in this content sidebar — it lives in the server rail as a nav
        // tile (next to Store / create-server), matching React. See rail.rs `nav-discover`.
        let nexus = nav_button(
            NavButton {
                id: "nav-nexus",
                label: "Nexus",
                icon: "icons/nexus-small.png",
                active_icon: "icons/nexus-small.png",
                active: self.nexus_page_open(),
                original_colors: true,
                external: false,
                trailing: None,
            },
            cx.listener(|this, _, _, cx| this.open_nexus_by_user(cx)),
        );

        let suggestions = self.sidebar_suggestions(cx);
        let section = div()
            .w_full()
            .h(px(24.0))
            .flex_none()
            .px(px(4.0))
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    // one step above "New group" so the title does not read smaller than the action
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(crate::i18n::tr("nav.messages"))),
            )
            .child(
                div()
                    .id("new-group")
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::accent_primary_text())
                    .hover(|s| s.text_color(alpha(Theme::accent_primary_text(), 0.8)))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, window, cx| this.open_create_group(window, cx)))
                    .child(SharedString::from(crate::i18n::tr("nav.newGroup"))),
            );

        div()
            .w_full()
            .flex_none()
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(search)
            .child(div().h(px(4.0)))
            .child(home)
            .child(friends)
            .child(tasks)
            .child(feed)
            .child(nexus)
            .children(suggestions)
            .child(div().h(px(8.0)))
            .child(div().h(px(1.0)).mx(px(4.0)).bg(Theme::border_subtle()))
            .child(section.mt(px(8.0)))
            .when(self.display_me().is_some() && !self.display_dms().iter().any(|dm| dm.is_group || dm.participant.is_some()), |sidebar| {
                sidebar.child(div().py(px(48.0)).px(px(4.0)).w_full().flex().flex_col().items_center().gap(px(4.0))
                    .child(div().size(px(56.0)).mb(px(12.0)).rounded(px(16.0)).bg(Theme::surface_inset()).flex().items_center().justify_center()
                        .child(icon("icons/solar-chat-round-bold-duotone.svg", 28.0, Theme::text_muted())))
                    .child(div().text_size(px(14.0)).font(crate::theme::inter(FontWeight::MEDIUM)).text_color(Theme::text_tertiary()).child(crate::i18n::tr("sidebar.noMessages")))
                    .child(div().w_full().text_center().text_size(px(12.0)).text_color(Theme::text_muted()).child(crate::i18n::tr("sidebar.startChatting"))))
            })
            .into_any_element()
    }
}

fn nav_badge(count: usize) -> AnyElement {
    crate::ui::UnreadBadge::new(0, count as u64).metrics(18.0, 18.0, 10.0, 6.0).bold().background(Theme::status_error())
        .into_any_element()
}
fn task_indicator(text: bool) -> AnyElement {
    div().id("nav-new-tasks").flex_none().flex().items_center().gap(px(5.0)).text_size(px(10.0))
        .font(crate::theme::inter(FontWeight::SEMIBOLD)).text_color(Theme::accent_primary_text())
        .child(div().size(px(6.0)).flex_none().rounded_full().bg(Theme::accent_primary()))
        .when(text, |d| d.child(crate::i18n::tr("tasks.newTasks")))
        .simple_tooltip("nav-new-tasks-tip", crate::i18n::tr("tasks.newTasks")).into_any_element()
}
