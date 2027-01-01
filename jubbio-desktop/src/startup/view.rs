//! Reuse the normal home layout while the session is being restored. These
//! presentation-only reads never expose a Session or populate the live stores.
use super::*;
use crate::{
    app_api::{CurrentUser, DMChannel, Friend, GuildSummary},
    gw_stores::GatewayStores,
    i18n::tr,
    navigation::Route,
    theme::Theme,
    ui,
    unread::Unread,
};
use gpui::{div, prelude::*, px, AnyElement, MouseButton, MouseDownEvent, Window};

impl HomeView {
    fn preview(&self) -> Option<&Snapshot> {
        match self.load {
            Load::Loading | Load::Failed(_) => self.startup.preview.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn display_me(&self) -> Option<&CurrentUser> {
        self.data().map(|d| &d.me).or_else(|| self.preview().map(|s| &s.me))
    }

    pub(crate) fn display_status(&self) -> i64 {
        self.preview().map_or(self.status, |s| crate::user_menu::status_value(&s.me.presence_status))
    }

    pub(crate) fn display_guilds(&self) -> &[GuildSummary] {
        self.data().map(|d| &d.guilds).or_else(|| self.preview().map(|s| &s.guilds))
            .map(Vec::as_slice).unwrap_or_default()
    }

    pub(crate) fn display_expanded(&self) -> &std::collections::HashSet<String> {
        self.preview().map_or(&self.expanded, |s| &s.expanded)
    }

    pub(crate) fn display_dms(&self) -> &[DMChannel] {
        self.data().map(|d| &d.dms).or_else(|| self.preview().map(|s| &s.dms))
            .map(Vec::as_slice).unwrap_or_default()
    }

    pub(crate) fn display_friends(&self) -> &[Friend] {
        self.data().map(|d| &d.friends).or_else(|| self.preview().map(|s| &s.friends))
            .map(Vec::as_slice).unwrap_or_default()
    }

    pub(crate) fn display_stores(&self) -> &GatewayStores {
        self.preview().map_or(&self.stores, |s| &s.stores)
    }

    pub(crate) fn display_unread(&self) -> &Unread {
        self.preview().map_or(&self.unread, |s| &s.unread)
    }

    pub(crate) fn display_inbox(&self) -> &[crate::inbox::Item] {
        &self.inbox.rows
    }

    pub(crate) fn display_inbox_count(&self) -> Option<usize> {
        self.preview().and_then(|s| s.inbox_count).or(self.inbox.count)
    }

    pub(crate) fn display_sidebar(&self) -> Option<&crate::sidebar::CachedSidebar> {
        self.preview().map(|s| &s.sidebar)
    }

    pub(crate) fn display_name(&self, user: impl Into<Option<i64>>, name: String) -> AnyElement {
        let Some(id) = user.into() else { return name.into_any_element() };
        // Keep the cached font until the first batch of live styles arrives.
        if !self.startup_shell() {
            if crate::name_style::style_of(id).is_some() {
                return crate::name_style::name(id, name);
            }
            crate::name_style::want(id);
        }
        let label = match self.display_stores().name_style(id).flatten() {
            Some(style) => crate::name_style::styled(style, name),
            None => name.into_any_element(),
        };
        if self.startup_shell() { label } else { crate::server_tag::with_tag(id, label) }
    }

    pub(crate) fn startup_shell(&self) -> bool {
        self.preview().is_some()
            || (self.startup.hydrated
                && matches!(self.load, Load::Ready(_))
                && (!self.realtime.snapshot_ready || self.realtime.error.is_some()))
    }

    pub(super) fn show_startup_logo(&self) -> bool {
        self.startup.slow && !self.startup_shell()
            && self.realtime.error.is_none() && !matches!(self.load, Load::Failed(_))
    }

    // A transparent layer blocks live controls but allows scrolling. The only
    // mouse targets behind it are visible navigation rows. Capture stable IDs,
    // never indices: READY may reorder or remove them before navigation.
    pub(crate) fn startup_target(&self, route: Route, cx: &Context<Self>) -> impl IntoElement {
        let home = cx.weak_entity();
        gpui::canvas(
            |bounds, window, _| window.insert_hitbox(bounds, gpui::HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase == gpui::DispatchPhase::Capture && event.button == MouseButton::Left
                        && hitbox.should_handle_scroll(window)
                    {
                        let _ = home.update(cx, |view, cx| {
                            if view.startup_shell() {
                                view.startup.selection = Some(route.clone());
                                cx.notify();
                            }
                        });
                    }
                });
            },
        ).absolute().inset_0()
    }

    fn startup_error(&self, message: String, cx: &mut Context<Self>) -> AnyElement {
        div()
            .absolute()
            .bottom(px(16.))
            .right(px(16.))
            .max_w_full()
            .occlude()
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(8.))
            .p(px(12.))
            .bg(Theme::surface_raised())
            .text_size(px(14.))
            .text_color(Theme::text_secondary())
            .child(message)
            .child(
                ui::Button::new("startup-retry", tr("common.retry"))
                    .variant(ui::ButtonVariant::Secondary)
                    .on_click(cx.listener(|view, _, _, cx| {
                        if matches!(view.load, Load::Failed(_)) {
                            view.start_restore(restore(Instant::now()), cx);
                        } else if view.realtime.error.is_some() {
                            view.delay_logo(Instant::now(), cx);
                            view.start_gateway(cx);
                        }
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    pub(crate) fn startup_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let error = match &self.load {
            Load::Failed(message) => Some(message.clone()),
            _ => self.realtime.error.clone(),
        };
        if self.show_startup_logo() {
            return div().size_full().debug_selector(|| "startup-logo".into())
                .child(ui::LoadingSpinner::new()).into_any_element();
        }
        let cached = self.startup_shell();
        let mut root = div()
            .debug_selector(move || if cached { "startup-cache".into() } else { "startup-placeholder".into() })
            .relative()
            .size_full()
            .flex()
            .bg(Theme::surface_base())
            .text_color(Theme::text_primary());
        if cached {
            let sidebar = self.panes(cx).dm_sidebar();
            let content = self.dashboard_page(window, cx);
            root = root
                .child(self.compose_shell(sidebar, content, None, false, window, cx))
                .child(div().absolute().inset_0().block_mouse_except_scroll());
        }
        root.children(error.map(|message| self.startup_error(message, cx))).into_any_element()
    }
}
