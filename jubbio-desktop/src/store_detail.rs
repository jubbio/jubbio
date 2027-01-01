//! The store app-detail sub-page (React `pages/app/StoreAppDetailPage.tsx`). Opened by clicking a
//! card on the App Store page (`app_store.rs`); it overlays the store list (the `store` state stays
//! alive so returning restores the scroll position). React is the single source of truth.
//!
//! Layout (top → bottom): a 176px banner header with a back button and a share button, then a
//! centered max-640px column pulled up over the banner holding the identity card (avatar + name +
//! @username + server count + created month, a type label, an "Add to server" button and — for a
//! GUI app with a bot — an "Add bot" button), a stats card (active servers + created-at), an About
//! section (bio + tags), a slash-commands list, an info/links card (privacy / terms / website /
//! app id) and a red report card. A floating add-bar fades in once the identity card scrolls out of
//! view (React uses an IntersectionObserver; here it is approximated from the scroll offset).
//!
//! The bot "Add to server" path opens the OAuth2 consent dialog (`store_oauth.rs`). The
//! GUI-install dialog (`StoreGuiInstallDialog`) is fully ported: it lists the servers the user can
//! manage, the published versions and the requested capabilities, and performs the real install
//! POST. The report dialog (`report_dialog.rs`) is wired for real.
use crate::app_api::GuildSummary;
use crate::home::{Fetch, HomeView};
use crate::rest::apps::AppsAPIVersionsResponse;
use crate::rest::developer::{
    get_public_application, get_public_application_commands, PublicApplication, PublicApplicationCommand,
};
use crate::rest::services::apps::protocol::AppCapability;
use crate::theme::{alpha, Theme};
use crate::ui::{icon, ScrollMetrics};
use gpui::{div, prelude::*, px, AnyElement, Context, FontWeight, ScrollHandle, SharedString, Window};

const MAX_CONTENT_W: f32 = 672.0; // React `max-w-2xl` (42rem).
/// How far the identity card (≈ banner 176 + card) must scroll off before the floating add-bar
/// shows. React observes the identity card with a -60px top root margin; this is the offset
/// approximation of that threshold.
const FLOATING_BAR_THRESHOLD: f32 = 260.0;

/// Open state of the store app-detail sub-page.
pub struct StoreDetailState {
    /// The app id being shown (from the clicked card).
    pub app_id: String,
    /// The fetched application (React `app`).
    pub app: Fetch<PublicApplication>,
    /// The fetched public slash commands (React `commands`; empty on failure).
    pub commands: Vec<PublicApplicationCommand>,
    pub scroll: ScrollHandle,
    /// Bumped on each (re)load so a late response for a previous app id is dropped.
    pub epoch: u64,
    /// React `installOpen`: the GUI-install dialog is open.
    pub install_open: bool,
    /// The guild chosen in the install dialog (id), empty until picked.
    pub install_guild: String,
    /// The latest published version, empty until the manifest loads.
    pub install_version: String,
    /// The fetched GUI releases for this app (React `releases`).
    pub install_releases: Fetch<Vec<AppsAPIVersionsResponse>>,
    /// The user's installable guilds (React `useBotInstallGuilds`).
    pub install_guilds: Fetch<Vec<GuildSummary>>,
    /// The install POST is in flight (React `busy`); blocks closing the dialog.
    pub install_busy: bool,
    /// The last install/versions/guilds request failed (React `error || guildError`).
    pub install_failed: bool,
    /// The server picker is expanded when set to `Some("guild")`.
    pub install_picker: Option<&'static str>,
    /// Guards the guilds/versions fetch against late responses (React effect `cancelled`).
    pub install_epoch: u64,
}

fn s(text: impl Into<String>) -> SharedString {
    SharedString::from(text.into())
}

fn tr(key: &str) -> String {
    crate::i18n::tr_dynamic(key).to_owned()
}

/// React `serverCount` label with the count interpolated (fallback "{n} sunucu").
fn server_count_label(count: i64) -> String {
    let label = crate::i18n::format("store.serverCount", &[("count", &count.to_string())]);
    if label == "store.serverCount" {
        format!("{count} sunucu")
    } else {
        label
    }
}

/// "Kas 2024" (React identity card: `{ year: 'numeric', month: 'short' }`).
fn created_month_year(created_at: &str) -> Option<String> {
    let parsed = chrono::DateTime::parse_from_rfc3339(created_at).ok()?;
    let local = parsed.with_timezone(&chrono::Local).date_naive();
    use chrono::Datelike;
    Some(crate::dates::label(crate::dates::Ymd { y: local.year(), m: local.month(), d: 1 }, crate::dates::DateStyle::MonthYear))
}

/// "9 Kasım 2024" (React stats card: `{ year: 'numeric', month: 'long', day: 'numeric' }`).
fn created_full(created_at: &str) -> Option<String> {
    let parsed = chrono::DateTime::parse_from_rfc3339(created_at).ok()?;
    let local = parsed.with_timezone(&chrono::Local).date_naive();
    use chrono::Datelike;
    Some(crate::dates::label(crate::dates::Ymd { y: local.year(), m: local.month(), d: local.day() }, crate::dates::DateStyle::Long))
}

/// React: the display name (GUI name, else bot display name / username, else the app name).
fn app_name(app: &PublicApplication) -> String {
    if app.gui_enabled == Some(true) {
        return app.name.clone();
    }
    app.bot
        .as_ref()
        .and_then(|bot| {
            bot.display_name
                .clone()
                .filter(|name| !name.is_empty())
                .or_else(|| (!bot.username.is_empty()).then(|| bot.username.clone()))
        })
        .unwrap_or_else(|| app.name.clone())
}

/// React: the bio (GUI description, else bot bio / description).
fn app_bio(app: &PublicApplication) -> String {
    if app.gui_enabled == Some(true) {
        return app.description.clone();
    }
    app.bot
        .as_ref()
        .and_then(|bot| bot.bio.clone().filter(|bio| !bio.is_empty()))
        .unwrap_or_else(|| app.description.clone())
}

fn app_avatar_url(app: &PublicApplication) -> Option<String> {
    app.bot
        .as_ref()
        .and_then(|bot| bot.avatar_url.clone())
        .or_else(|| app.avatar_url.clone())
}

fn app_banner_url(app: &PublicApplication) -> Option<String> {
    app.bot.as_ref().and_then(|bot| bot.banner_url.clone())
}

/// React i18n label for a GUI install capability (`store.gui.capabilities.{kind}`).
fn capability_label(cap: &AppCapability) -> String {
    let key: &str = match cap {
        AppCapability::Rooms => "store.gui.capabilities.rooms",
        AppCapability::Documents => "store.gui.capabilities.documents",
        AppCapability::Notifications => "store.gui.capabilities.notifications",
        AppCapability::Jobs => "store.gui.capabilities.jobs",
        AppCapability::Voice => "store.gui.capabilities.voice",
        AppCapability::Other => "moderation.other",
    };
    tr(key)
}

/// React `useBotInstallGuilds`: owner, or ADMINISTRATOR (8) / MANAGE_GUILD (32).
fn guild_can_install(guild: &GuildSummary) -> bool {
    guild.is_owner == Some(true)
        || guild
            .permissions
            .as_deref()
            .and_then(|permissions| permissions.parse::<u64>().ok())
            .map(|permissions| permissions & (8 | 32) != 0)
            .unwrap_or(false)
}

/// The wire name of a capability (React passes the raw manifest strings to the install POST).
fn capability_key(cap: &AppCapability) -> Option<&'static str> {
    match cap {
        AppCapability::Rooms => Some("rooms"),
        AppCapability::Documents => Some("documents"),
        AppCapability::Notifications => Some("notifications"),
        AppCapability::Jobs => Some("jobs"),
        AppCapability::Voice => Some("voice"),
        // `#[serde(other)]` drops the original string: an unknown capability cannot be sent.
        AppCapability::Other => None,
    }
}

impl HomeView {
    /// Opens the store app-detail sub-page for an app id (React route `/app/store/:appId`) and
    /// fetches the application + its public commands. Requires the store list to already be open.
    pub fn open_store_detail(&mut self, app_id: String, cx: &mut Context<Self>) {
        self.show_store_detail(app_id.clone(), cx);
        self.nav.record(crate::navigation::Route::StoreApp(app_id));
    }

    pub(crate) fn show_store_detail(&mut self, app_id: String, cx: &mut Context<Self>) {
        if self.store_detail.as_ref().is_some_and(|state| state.app_id == app_id) && self.store.is_some() {
            return;
        }
        if self.store.is_none() {
            self.open_store(cx);
        }
        self.prepare_route(&crate::navigation::Route::StoreApp(app_id.clone()), cx);
        self.clear_idle_store_oauth_on_navigation();
        let epoch = crate::navigation::next_request_epoch();
        self.store_detail = Some(StoreDetailState {
            app_id: app_id.clone(),
            app: Fetch::Loading,
            commands: Vec::new(),
            scroll: ScrollHandle::new(),
            epoch,
            install_open: false,
            install_guild: String::new(),
            install_version: String::new(),
            install_releases: Fetch::Loading,
            install_guilds: Fetch::Loading,
            install_busy: false,
            install_failed: false,
            install_picker: None,
            install_epoch: 0,
        });
        self.load_store_detail(app_id, epoch, cx);
        cx.notify();
    }

    /// Returns to the store list (React `handleBack`): keeps the store state so the list restores
    /// its scroll position.
    fn close_store_detail(&mut self, cx: &mut Context<Self>) {
        if self.store_detail.is_some() {
            self.return_to_store(cx);
        }
    }

    fn load_store_detail(&mut self, app_id: String, epoch: u64, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            let app = get_public_application(&api, &app_id)?;
            // React fetches the commands in parallel and swallows their failure (empty on error).
            let commands = get_public_application_commands(&api, &app_id).unwrap_or_default();
            Ok::<_, crate::app_api::ApiError>((app, commands))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.store_detail.as_mut() else {
                    return;
                };
                if state.epoch != epoch {
                    return;
                }
                match result {
                    Ok((app, commands)) => {
                        state.app = Fetch::Ready(app);
                        state.commands = commands;
                    }
                    // React: a failed load navigates back to the discover apps list; here we just
                    // return to the store list.
                    Err(error) => state.app = Fetch::Failed(error.message),
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---- GUI install dialog ----

    /// React `handleAddToServer`: a GUI app opens the install dialog; a bot opens the OAuth2 modal,
    /// with the same bot scope and zero permission mask as the React store.
    fn store_detail_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let gui = self
            .store_detail
            .as_ref()
            .and_then(|s| {
                if let Fetch::Ready(app) = &s.app {
                    Some(app.gui_enabled == Some(true))
                } else {
                    None
                }
            })
            .unwrap_or(false);
        if gui {
            self.open_install_dialog(cx);
        } else {
            self.store_bot_menu(window, cx);
        }
    }

    pub(crate) fn open_install_dialog(&mut self, cx: &mut Context<Self>) {
        let (app_id, epoch) = match self.store_detail.as_mut() {
            Some(state) => {
                state.install_open = true;
                state.install_epoch = crate::navigation::next_request_epoch();
                state.install_guild.clear();
                state.install_version.clear();
                state.install_releases = Fetch::Loading;
                state.install_guilds = Fetch::Loading;
                state.install_busy = false;
                state.install_failed = false;
                state.install_picker = None;
                (state.app_id.clone(), state.install_epoch)
            }
            None => return,
        };
        cx.notify();
        self.fetch_install_data(app_id, epoch, cx);
    }

    /// React retry: refetch both the guilds and the versions, resetting the selections.
    fn install_retry(&mut self, cx: &mut Context<Self>) {
        let (app_id, epoch) = match self.store_detail.as_mut() {
            Some(state) if !state.install_busy => {
                state.install_epoch = crate::navigation::next_request_epoch();
                state.install_guild.clear();
                state.install_version.clear();
                state.install_releases = Fetch::Loading;
                state.install_guilds = Fetch::Loading;
                state.install_failed = false;
                state.install_picker = None;
                (state.app_id.clone(), state.install_epoch)
            }
            _ => return,
        };
        cx.notify();
        self.fetch_install_data(app_id, epoch, cx);
    }

    /// Fetches the installable guilds (React `useBotInstallGuilds`) and the published versions
    /// (React `appsAPI.versions`) in one background pass.
    fn fetch_install_data(&mut self, app_id: String, epoch: u64, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            if let Some(state) = self.store_detail.as_mut() {
                let message = tr("store.gui.failed");
                state.install_guilds = Fetch::Failed(message.clone());
                state.install_releases = Fetch::Failed(message);
                state.install_failed = true;
                cx.notify();
            }
            return;
        };
        let work = cx.background_spawn(async move {
            let api = match crate::app_api::AppApi::for_session(session, 0) {
                Ok(api) => api,
                Err(error) => return (Err(error.message.clone()), Err(error.message)),
            };
            let guilds = api.list_guilds().map_err(|error| error.message);
            let versions = crate::rest::apps::versions(&api, &app_id)
                .map(|data| data.data)
                .map_err(|error| error.message);
            (guilds, versions)
        });
        cx.spawn(async move |this, cx| {
            let (guilds, versions) = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.store_detail.as_mut() else {
                    return;
                };
                if !state.install_open || state.install_epoch != epoch {
                    return;
                }
                match guilds {
                    Ok(rows) => {
                        state.install_guilds = Fetch::Ready(rows.into_iter().filter(guild_can_install).collect());
                    }
                    Err(message) => {
                        state.install_guilds = Fetch::Failed(message);
                        state.install_failed = true;
                    }
                }
                match versions {
                    Ok(rows) => {
                        state.install_version = rows.first().map(|row| row.version.clone()).unwrap_or_default();
                        state.install_releases = Fetch::Ready(rows.into_iter().take(1).collect());
                    }
                    Err(message) => {
                        state.install_releases = Fetch::Failed(message);
                        state.install_failed = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn close_install_dialog(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.store_detail.as_mut() {
            // React ignores `onOpenChange` while the install POST is in flight.
            if state.install_open && !state.install_busy {
                state.install_open = false;
                cx.notify();
            }
        }
    }

    fn install_pick(&mut self, kind: &'static str, value: String, cx: &mut Context<Self>) {
        if let Some(state) = self.store_detail.as_mut() {
            match kind {
                "guild" => state.install_guild = value,
                _ => return,
            }
            state.install_picker = None;
            cx.notify();
        }
    }

    /// React `install`: POST the chosen guild/application/version with the selected manifest's
    /// capabilities and close on success; on failure keep the dialog open and show retry.
    fn install_submit(&mut self, cx: &mut Context<Self>) {
        let scope = self.store_detail.as_ref().map(|state| state.install_guild.clone());
        if !self.guard_moderation(crate::moderation_ui::Action::AppManage, scope.as_deref(), cx) { return; }
        let generation = self.realtime.generation;
        let Some((dialog_app, dialog_epoch)) = self
            .store_detail
            .as_ref()
            .map(|state| (state.app_id.clone(), state.install_epoch))
        else {
            return;
        };
        let (app_id, guild_id, version, approved) = {
            let Some(state) = self.store_detail.as_mut() else {
                return;
            };
            if state.install_busy || state.install_guild.is_empty() {
                return;
            }
            if !matches!(&state.install_guilds,Fetch::Ready(rows) if rows.iter().any(|guild|guild.id==state.install_guild))
            {
                return;
            }
            let Fetch::Ready(releases) = &state.install_releases else {
                return;
            };
            let Some(selected) = releases.iter().find(|row| row.version == state.install_version) else {
                return;
            };
            let approved: Vec<String> = selected
                .manifest
                .capabilities
                .iter()
                .filter_map(capability_key)
                .map(str::to_owned)
                .collect();
            (
                state.app_id.clone(),
                state.install_guild.clone(),
                state.install_version.clone(),
                approved,
            )
        };
        if let Some(state) = self.store_detail.as_mut() {
            state.install_busy = true;
            state.install_failed = false;
            state.install_picker = None;
        }
        cx.notify();

        let Some(session) = self.data().map(|data| data.session.clone()) else {
            if let Some(state) = self.store_detail.as_mut() {
                state.install_busy = false;
                state.install_failed = true;
            }
            cx.notify();
            return;
        };
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            crate::rest::apps::install(&api, &guild_id, &app_id, &version, &approved)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation
                    || !this.store_detail.as_ref().is_some_and(|state| {
                        state.app_id == dialog_app && state.install_epoch == dialog_epoch && state.install_open
                    })
                {
                    return;
                }
                if let Some(state) = this.store_detail.as_mut() {
                    state.install_busy = false;
                    match result {
                        Ok(_) => {
                            state.install_open = false;
                        }
                        Err(_) => state.install_failed = true,
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---- rendering ----

    /// The whole app-detail sub-page (fills the full-width body right of the rail).
    pub fn store_detail_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (loading, failed, app) = match self.store_detail.as_ref().map(|s| &s.app) {
            Some(Fetch::Loading) => (true, None, None),
            Some(Fetch::Failed(error)) => (false, Some(error.clone()), None),
            Some(Fetch::Ready(app)) => (false, None, Some(app.clone())),
            None => (true, None, None),
        };

        let body: AnyElement = if loading {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(crate::ui::spinner(
                    "store-detail-loading",
                    32.0,
                    Theme::accent_primary(),
                ))
                .into_any_element()
        } else if let Some(message) = failed {
            self.store_detail_error(message, cx)
        } else if let Some(app) = app {
            self.store_detail_content(&app, cx)
        } else {
            div().flex_1().into_any_element()
        };

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .bg(Theme::surface_base())
            .child(body)
            .child(self.floating_user_panel(cx))
            .into_any_element()
    }

    /// React portals the install dialog to the body. Rendering it here (the window root, see
    /// `render_body`) dims the rail too and centers the card on the whole window.
    pub(crate) fn install_dialog_root(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.store_oauth.is_some() {
            return None;
        }
        let app = match self.store_detail.as_ref().map(|state| &state.app) {
            Some(Fetch::Ready(app)) => app.clone(),
            _ => return None,
        };
        self.install_dialog_layer(&app, window, cx)
    }

    fn store_detail_error(&mut self, message: String, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .text_color(Theme::text_muted())
                    .child(s(message)),
            )
            .child(
                crate::ui::Btn::new("store-detail-back", tr("common.back"))
                    .kind(crate::ui::BtnKind::Secondary)
                    .on_click({
                        let this = cx.entity();
                        move |_, _, cx| this.update(cx, |view, cx| view.close_store_detail(cx))
                    }),
            )
            .into_any_element()
    }

    fn store_detail_content(&mut self, app: &PublicApplication, cx: &mut Context<Self>) -> AnyElement {
        let name = app_name(app);
        let avatar_url = app_avatar_url(app);
        let banner_url = app_banner_url(app);

        // Floating add-bar visibility from the scroll offset (React IntersectionObserver proxy).
        let scrolled = self
            .store_detail
            .as_ref()
            .map(|s| ScrollMetrics::from_div(&s.scroll).scrolled)
            .unwrap_or(0.0);
        let show_floating = scrolled > FLOATING_BAR_THRESHOLD;

        // Banner header (176px) with the back + share buttons overlaid.
        let header = self.store_detail_header(banner_url.as_deref(), cx);

        // React pads the content by the user-panel clearance + 112px so the last card scrolls
        // clear of the floating add bar.
        let clearance = self.user_panel_clearance();

        // The identity card + the rest of the sections, in a centered 672px column pulled up over
        // the banner (React `-mt-12`).
        let identity = self.store_detail_identity(app, &name, avatar_url.as_deref(), cx);
        let stats = self.store_detail_stats(app);
        let about = self.store_detail_about(app);
        let commands = self.store_detail_commands(cx);
        let info = self.store_detail_info(app, cx);
        let report = self.store_detail_report_card(cx);

        let column = div()
            // A definite width, not `w_full + max_w`: Taffy measures a flex item's auto height at
            // the row's full width and only then clamps it to 672, so the About card (whose long
            // URL wraps tall only at the narrow width) overflowed 63px into the bottom padding.
            .w(px(MAX_CONTENT_W))
            .max_w_full()
            .px(px(16.0))
            .mt(px(-48.0))
            .pb(px(clearance + 112.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(identity)
            .child(stats)
            .child(about)
            .children(commands)
            .child(info)
            .child(report);

        let scroll = self.store_detail.as_ref().map(|s| s.scroll.clone()).unwrap_or_default();
        // NOT a flex container: as a flex column Taffy shrinks the children to the viewport height,
        // which clipped the banner and the cards that hide overflow (stats / report). Block flow
        // stacks them at their natural height, so the region scrolls instead (see report_dialog.rs).
        let scroll_region = div()
            .id("store-detail-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .child(header)
            .child(div().w_full().flex().justify_center().child(column));

        // The floating add-bar overlays the scroll region. The install dialog is rendered at the
        // window root instead (`install_dialog_root`) so its scrim covers the rail and it centers
        // on the whole window, like React's portal.
        let floating = show_floating.then(|| self.store_detail_floating_bar(app, &name, avatar_url.as_deref(), cx));

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .bg(Theme::surface_base())
            .child(scroll_region)
            .child(crate::ui::scrollbar::div_scrollbar("store-detail-scrollbar", &scroll))
            .children(floating)
            .into_any_element()
    }

    /// The 176px banner header with the back button (top-left) and share button (top-right). React
    /// `h-44` with a 70%-opacity cover image + a top-up gradient scrim.
    fn store_detail_header(&mut self, banner_url: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        // The page fills what the left panel leaves of the window: cut the picture to that width so the
        // rounded corners of the banner are the picture's own (a Cover crop would hide them).
        let width = (self.viewport_w - self.panel_width(self.viewport_w, self.nav_vertical(), false)).max(320.0).round() as u32;
        let banner_image = banner_url.and_then(|url| {
            self.images
                .get_cover(url, width, 176, cx)
                .map(|rendered| (url.to_owned(), rendered))
        });

        let back_btn = div()
            .id("store-detail-back-btn")
            .size(px(36.0))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(alpha(crate::theme::tw::black(), 0.4))
            .hover(|s| s.bg(alpha(crate::theme::tw::black(), 0.6)))
            .child(icon("icons/lucide-arrow-left.svg", 20.0, Theme::text_primary()))
            .on_click(cx.listener(|this, _, _, cx| this.close_store_detail(cx)));

        let share_btn = div()
            .id("store-detail-share-btn")
            .size(px(36.0))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(alpha(crate::theme::tw::black(), 0.4))
            .hover(|s| s.bg(alpha(crate::theme::tw::black(), 0.6)))
            // React shows a share icon; no real share action (web `navigator.share` has no desktop
            // equivalent here) — kept visual-only like React's unhandled button. No `solar` share
            // glyph is bundled, so the link duotone stands in.
            .child(icon("icons/solar-link-bold-duotone.svg", 20.0, Theme::text_primary()));

        div()
            .relative()
            .w_full()
            .h(px(176.0))
            .overflow_hidden()
            .rounded_t(px(12.0))
            .bg(gpui::linear_gradient(
                135.0,
                gpui::linear_color_stop(Theme::surface_overlay(), 0.0),
                gpui::linear_color_stop(Theme::surface_raised(), 1.0),
            ))
            // Banner image (React `object-cover opacity-70`). The banner has rounded top corners, so
            // the image is cut to its box (`get_cover`) and carries the radius itself.
            .children(banner_image.map(|(url, rendered)| {
                crate::media::picture(rendered, format!("store-detail-banner-{url}"))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .object_fit(gpui::ObjectFit::Cover)
                    .rounded_t(px(12.0))
                    .opacity(0.7)
            }))
            // Bottom-up scrim into the page background (React `from-surface-base`).
            .child(div().absolute().inset_0().rounded_t(px(12.0)).bg(gpui::linear_gradient(
                0.0,
                gpui::linear_color_stop(Theme::surface_base(), 0.0),
                gpui::linear_color_stop(alpha(Theme::surface_base(), 0.0), 1.0),
            )))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .p(px(16.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(back_btn)
                    .child(share_btn),
            )
            .into_any_element()
    }

    /// The identity card: avatar + name + @username + server count + created month, the type label,
    /// the add-to-server button and (GUI + bot) the add-bot button.
    fn store_detail_identity(
        &mut self,
        app: &PublicApplication,
        name: &str,
        avatar_url: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_gui = app.gui_enabled == Some(true);
        let avatar = self.avatar_shaped(avatar_url, name, 80.0, 24.0, Some(16.0), cx);
        let username = app.bot.as_ref().map(|b| b.username.clone()).filter(|u| !u.is_empty());
        let created = created_month_year(&app.created_at);
        let type_label = if is_gui {
            tr("store.types.gui")
        } else {
            tr("store.types.bot")
        };
        let add_label = if is_gui {
            tr("store.gui.install")
        } else {
            tr("store.add")
        };

        let mut meta = div().flex().items_center().gap(px(12.0)).mt(px(8.0)).child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(14.0))
                .text_color(Theme::text_tertiary())
                .child(icon(
                    "icons/solar-users-group-rounded-bold-duotone.svg",
                    16.0,
                    Theme::text_tertiary(),
                ))
                .child(s(server_count_label(app.guild_count))),
        );
        if let Some(created) = created.clone() {
            meta = meta.child(div().text_color(Theme::text_muted()).child(s("•"))).child(
                div()
                    .text_size(px(14.0))
                    .text_color(Theme::text_tertiary())
                    .child(s(created)),
            );
        }

        let head = div()
            .flex()
            .gap(px(16.0))
            .child(
                div()
                    .flex_none()
                    .rounded(px(16.0))
                    .border(px(2.0))
                    .border_color(Theme::surface_overlay())
                    .child(avatar),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        crate::app_store::store_name_row(app, "detail", div()
                            .text_size(px(20.0))
                            .font(crate::theme::inter(FontWeight::BOLD))
                            .text_color(Theme::text_primary())
                            .child(s(name.to_owned()))),
                    )
                    .children(username.map(|u| {
                        div()
                            .text_size(px(14.0))
                            .text_color(Theme::text_tertiary())
                            .child(s(format!("@{u}")))
                    }))
                    .child(meta),
            );

        let add_btn = crate::ui::Btn::new("store-detail-add", add_label)
            .kind(crate::ui::BtnKind::Default)
            .on_click({
                let this = cx.entity();
                move |_, window, cx| this.update(cx, |view, cx| view.store_detail_add(window, cx))
            });

        // React: a GUI app that also has a bot offers the separate OAuth bot install path.
        let add_bot = (is_gui && app.bot.is_some()).then(|| {
            let this = cx.entity();
            // Web: `<Button variant="outline" className="w-full">`, raised under `.dev-ui`.
            crate::ui::Button::new("store-detail-add-bot", tr("store.gui.addBot"))
                .variant(crate::ui::ButtonVariant::Outline)
                .raised()
                .full_width()
                .on_click(move |_, window, cx| {
                    this.update(cx, |view, cx| view.store_bot_menu(window, cx));
                })
        });

        div()
            .w_full()
            .relative()
            .rounded(px(16.0))
            .bg(alpha(Theme::surface_raised(), 0.8))
            .p(px(16.0))
            .flex()
            .flex_col()
            .child(crate::ui::raised_fill(16.0))
            .child(head)
            .child(
                div()
                    .mt(px(12.0))
                    .text_size(px(12.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_muted())
                    .child(s(type_label)),
            )
            .child(div().mt(px(16.0)).w_full().child(add_btn))
            .children(add_bot.map(|b| div().mt(px(8.0)).w_full().child(b)))
            .child(crate::ui::raised_edge(16.0))
            .into_any_element()
    }

    /// The stats card: active-servers row + (when known) a created-at row. React `Stats Card`.
    fn store_detail_stats(&mut self, app: &PublicApplication) -> AnyElement {
        let created = created_full(&app.created_at);
        let active_row = stat_row(
            "icons/solar-users-group-rounded-bold-duotone.svg",
            Theme::status_info(),
            alpha(Theme::status_info(), 0.2),
            tr("store.detail.activeServers"),
            crate::i18n::format("store.detail.usedInServers", &[("count", &app.guild_count.to_string())]),
            app.guild_count.to_string(),
        );
        let created_row = created.map(|created| {
            stat_row(
                "icons/solar-calendar-bold-duotone.svg",
                gpui::rgb(0xa855f7), // purple-500
                alpha(gpui::rgb(0xa855f7), 0.2),
                tr("store.detail.createdAt"),
                tr("store.detail.createdAtDesc"),
                created,
            )
        });

        section_card(vec![Some(active_row), created_row])
    }

    /// The About section: bio + tags. React `About Section`.
    fn store_detail_about(&mut self, app: &PublicApplication) -> AnyElement {
        let bio = app_bio(app);
        let bio = if bio.trim().is_empty() {
            tr("store.detail.noDescription")
        } else {
            bio
        };
        let mut inner = div()
            .w_full()
            .relative()
            .rounded(px(16.0))
            .bg(alpha(Theme::surface_raised(), 0.5))
            .p(px(16.0))
            .child(crate::ui::raised_fill(16.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(21.0))
                    .text_color(Theme::text_secondary())
                    .child(s(bio)),
            );
        if !app.tags.is_empty() {
            let mut tags = div()
                .mt(px(16.0))
                .pt(px(16.0))
                .border_t_1()
                .border_color(alpha(Theme::border_default(), 0.5))
                .flex()
                .flex_wrap()
                .gap(px(8.0));
            for tag in &app.tags {
                tags = tags.child(
                    div()
                        .px(px(12.0))
                        .py(px(4.0))
                        .rounded_full()
                        .bg(jubbio_ui::chip_bg())
                        .text_size(px(12.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(s(tag.clone())),
                );
            }
            inner = inner.child(tags);
        }
        let inner = inner.child(crate::ui::raised_edge(16.0));

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(section_header(tr("store.detail.about")))
            .child(inner)
            .into_any_element()
    }

    /// The slash-commands list (React `Slash Commands`), shown only when there are any.
    fn store_detail_commands(&mut self, _cx: &mut Context<Self>) -> Option<AnyElement> {
        let commands = self
            .store_detail
            .as_ref()
            .map(|s| s.commands.clone())
            .unwrap_or_default();
        if commands.is_empty() {
            return None;
        }
        let heading = format!("{} ({})", tr("store.detail.commands"), commands.len());
        let mut list = div()
            .w_full()
            .relative()
            .rounded(px(16.0))
            .overflow_hidden()
            .bg(alpha(Theme::surface_raised(), 0.5))
            .flex()
            .flex_col()
            .child(crate::ui::raised_fill(16.0));
        let last = commands.len().saturating_sub(1);
        for (index, cmd) in commands.iter().enumerate() {
            let mut row = div()
                .px(px(16.0))
                .py(px(12.0))
                .flex()
                .flex_col()
                .when(index != last, |d| {
                    d.border_b_1().border_color(alpha(Theme::border_default(), 0.5))
                })
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_family("Consolas")
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::accent_primary_text())
                        .child(s(format!("/{}", cmd.name))),
                )
                .child(
                    div()
                        .mt(px(2.0))
                        .text_size(px(12.0))
                        .text_color(Theme::text_muted())
                        .child(s(cmd.description.clone())),
                );
            if let Some(options) = cmd.options.as_ref().filter(|o| !o.is_empty()) {
                let mut opt_row = div().mt(px(8.0)).flex().flex_wrap().gap(px(6.0));
                for opt in options {
                    let required = opt.required == Some(true);
                    let (bg, fg) = if required {
                        (alpha(Theme::accent_primary(), 0.1), Theme::accent_primary_text())
                    } else {
                        (jubbio_ui::chip_bg(), Theme::text_muted())
                    };
                    opt_row = opt_row.child(
                        div()
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(bg)
                            .font_family("Consolas")
                            .text_size(px(10.0))
                            .text_color(fg)
                            .child(s(format!("{}{}", opt.name, if required { "*" } else { "" }))),
                    );
                }
                row = row.child(opt_row);
            }
            list = list.child(row);
        }
        let list = list.child(crate::ui::raised_edge(16.0));

        Some(
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(section_header(heading))
                .child(list)
                .into_any_element(),
        )
    }

    /// The info/links card: privacy policy, terms, website, and the app id. React `Info Card`.
    fn store_detail_info(&mut self, app: &PublicApplication, cx: &mut Context<Self>) -> AnyElement {
        let mut rows: Vec<Option<AnyElement>> = Vec::new();

        if let Some(url) = app.privacy_policy_url.clone().filter(|u| !u.is_empty()) {
            rows.push(Some(self.store_detail_link_row(
                "store-detail-privacy",
                "icons/solar-shield-bold-duotone.svg",
                tr("store.detail.privacyPolicy"),
                url,
                cx,
            )));
        }
        if let Some(url) = app.terms_of_service_url.clone().filter(|u| !u.is_empty()) {
            rows.push(Some(self.store_detail_link_row(
                "store-detail-terms",
                "icons/solar-file-text-bold-duotone.svg",
                tr("store.detail.termsOfService"),
                url,
                cx,
            )));
        }
        if let Some(url) = app.custom_install_url.clone().filter(|u| !u.is_empty()) {
            rows.push(Some(self.store_detail_link_row(
                "store-detail-website",
                "icons/solar-link-bold-duotone.svg",
                tr("store.detail.website"),
                url,
                cx,
            )));
        }
        // App id — always visible (React: a non-clickable row).
        rows.push(Some(info_row_static(
            "icons/solar-hashtag-bold-duotone.svg",
            tr("store.detail.appId"),
            app.id.clone(),
        )));

        div()
            .w_full()
            .flex()
            .flex_col()
            .child(section_header(tr("store.detail.info")))
            .child(section_card(rows))
            .into_any_element()
    }

    fn store_detail_link_row(
        &mut self,
        id: &'static str,
        icon_path: &'static str,
        label: String,
        url: String,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let open_url = url.clone();
        div()
            .id(SharedString::from(id))
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .cursor_pointer()
            .hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5)))
            .child(info_icon_tile(
                icon_path,
                jubbio_ui::chip_bg(),
                Theme::text_tertiary(),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(s(label)),
                    )
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_size(px(12.0))
                            .text_color(Theme::text_muted())
                            .child(s(url)),
                    ),
            )
            .child(icon(
                "icons/lucide-arrow-up-right.svg",
                16.0,
                Theme::text_muted(),
            ))
            .on_click(move |_, _, cx| cx.open_url(&open_url))
            .into_any_element()
    }

    /// The red report card (React `Report Card`): opens the app report dialog.
    fn store_detail_report_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (app_id, app_name) = self
            .store_detail
            .as_ref()
            .and_then(|s| {
                if let Fetch::Ready(app) = &s.app {
                    Some((app.id.clone(), app_name(app)))
                } else {
                    None
                }
            })
            .unwrap_or_default();
        let red = gpui::rgb(0xf87171); // red-400
        let red_bg = gpui::rgb(0x7f1d1d); // red-900
                                          // `flex_shrink_0`: a card that hides overflow may otherwise be shrunk by the page column
                                          // and clip its row (see `section_card`).
        div()
            .w_full()
            .flex_shrink_0()
            .rounded(px(16.0))
            .overflow_hidden()
            .border_1()
            .border_color(alpha(red_bg, 0.3))
            .bg(alpha(red_bg, 0.2))
            .child(
                div()
                    .id("store-detail-report")
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(alpha(red_bg, 0.3)))
                    .child(info_icon_tile(
                        "icons/solar-danger-triangle-bold-duotone.svg",
                        alpha(red, 0.2),
                        red,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(gpui::rgb(0xfecaca)) // red-200
                                    .child(s(tr("store.detail.reportApp"))),
                            )
                            .child(div().text_size(px(12.0)).text_color(alpha(red, 0.7)).child(s(tr(
                                "store.detail.reportAppDesc",
                            )))),
                    )
                    .child(icon("icons/lucide-chevron-right.svg", 16.0, red))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_report_app(app_id.clone(), app_name.clone(), cx);
                    })),
            )
            .into_any_element()
    }

    /// The floating add-bar that fades in once the identity card scrolls off. React `Floating Bar`.
    fn store_detail_floating_bar(
        &mut self,
        app: &PublicApplication,
        name: &str,
        avatar_url: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let clearance = self.user_panel_clearance();
        let is_gui = app.gui_enabled == Some(true);
        let avatar = self.avatar_shaped(avatar_url, name, 40.0, 14.0, Some(12.0), cx);
        let add_label = if is_gui {
            tr("store.gui.install")
        } else {
            tr("store.add")
        };
        div()
            .absolute()
            .bottom(px(clearance + 16.0))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .w(px(400.0))
                    .max_w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(16.0))
                    .py(px(12.0))
                    .relative()
                    .rounded(px(16.0))
                    .bg(alpha(Theme::surface_raised(), 0.95))
                    .child(crate::ui::raised_fill(16.0))
                    .child(div().flex_none().child(avatar))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                crate::app_store::store_name_row(app, "detail-floating", div()
                                    .w_full()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(s(name.to_owned()))),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(Theme::text_tertiary())
                                    .child(s(server_count_label(app.guild_count))),
                            ),
                    )
                    .child(
                        // `Btn` is full-width by default; in this flex row that would eat all the
                        // space and crush the name/count column to one-char-per-line. Cap it to a
                        // compact fixed width (React's floating-bar button) and keep it flex_none.
                        div().flex_none().w(px(152.0)).child(
                            crate::ui::Btn::new("store-detail-floating-add", add_label)
                                .kind(crate::ui::BtnKind::Default)
                                .height(36.0)
                                .on_click({
                                    let this = cx.entity();
                                    move |_, window, cx| this.update(cx, |view, cx| view.store_detail_add(window, cx))
                                }),
                        ),
                    )
                    .child(crate::ui::raised_edge(16.0)),
            )
            .into_any_element()
    }

    /// The GUI-install dialog (React `StoreGuiInstallDialog`): server + version selectors, a
    /// permissions preview, an error/retry row and the real install POST.
    fn install_dialog_layer(
        &mut self,
        app: &PublicApplication,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let state = self.store_detail.as_ref()?;
        if !state.install_open {
            return None;
        }
        let busy = state.install_busy;
        let picker = state.install_picker;
        let selected_guild = state.install_guild.clone();
        let selected_version = state.install_version.clone();
        let loading =
            matches!(&state.install_guilds, Fetch::Loading) || matches!(&state.install_releases, Fetch::Loading);
        let guild_failed = matches!(&state.install_guilds, Fetch::Failed(_));
        let failed = state.install_failed || guild_failed || matches!(&state.install_releases, Fetch::Failed(_));
        let guild_rows = match &state.install_guilds {
            Fetch::Ready(rows) => rows.clone(),
            _ => Vec::new(),
        };
        let release_rows = match &state.install_releases {
            Fetch::Ready(rows) => rows.clone(),
            _ => Vec::new(),
        };
        let guild_options: Vec<(String, String)> = guild_rows.iter().map(|g| (g.id.clone(), g.name.clone())).collect();
        let selected = release_rows.iter().find(|row| row.version == selected_version);

        let this = cx.entity();
        let server_field = install_select_field(
            &this,
            "guild",
            &selected_guild,
            &tr("store.gui.selectServer"),
            &guild_options,
            picker == Some("guild"),
            busy,
        );
        let version_field = div()
            .text_size(px(14.0))
            .text_color(Theme::text_primary())
            .child(SharedString::from(if selected_version.is_empty() {
                tr("store.gui.noVersions").to_string()
            } else {
                format!("v{selected_version}")
            }));

        let mut fields = div().flex().flex_col().gap(px(16.0)).child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(Theme::text_tertiary())
                        .child(s(tr("store.gui.server"))),
                )
                .child(server_field),
        );
        // React shows this only when the guild list loaded empty (not on a fetch error).
        if guild_options.is_empty() && !guild_failed && !loading {
            fields = fields.child(
                div()
                    .text_size(px(14.0))
                    .text_color(Theme::text_muted())
                    .child(s(tr("store.gui.noServers"))),
            );
        }
        fields = fields.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(Theme::text_tertiary())
                        .child(s(tr("apps.version"))),
                )
                .child(version_field),
        );
        if let Some(row) = selected {
            let mut panel = div()
                .w_full()
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_default())
                .bg(alpha(Theme::surface_base(), 0.6))
                .px(px(16.0))
                .py(px(12.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(s(tr("store.gui.permissions"))),
                );
            if !row.manifest.capabilities.is_empty() {
                let mut list = div().mt(px(8.0)).flex().flex_col().gap(px(4.0));
                for capability in &row.manifest.capabilities {
                    list = list.child(
                        div()
                            .text_size(px(14.0))
                            .text_color(Theme::text_muted())
                            .child(s(capability_label(capability))),
                    );
                }
                panel = panel.child(list);
            }
            if !row.manifest.network_origins.is_empty() {
                panel = panel.child(
                    div().mt(px(12.0)).text_size(px(14.0)).text_color(Theme::text_secondary())
                        .child(s(tr("apps.networkAccess"))),
                );
                for origin in &row.manifest.network_origins {
                    panel = panel.child(
                        div().mt(px(4.0)).text_size(px(14.0)).text_color(Theme::text_muted())
                            .child(SharedString::from(origin.clone())),
                    );
                }
            }
            fields = fields.child(panel);
        }

        let body: AnyElement = if loading {
            // the form's own shape (label + select, label + select, permissions card), pulsing like the store's skeletons
            let bar = |w: Option<f32>, h: f32, radius: f32, opacity: f32| {
                let el = div().h(px(h)).rounded(px(radius)).bg(alpha(Theme::surface_overlay(), opacity));
                match w { Some(w) => el.w(px(w)), None => el.w_full() }
            };
            let field = |label_w: f32| {
                div().w_full().flex().flex_col().gap(px(8.0))
                    .child(bar(Some(label_w), 12.0, 4.0, 0.6))
                    .child(bar(None, 42.0, 8.0, 0.5))
            };
            let card = div().w_full().rounded(px(12.0)).border_1().border_color(alpha(Theme::border_default(), 0.5))
                .px(px(16.0)).py(px(12.0)).flex().flex_col().gap(px(8.0))
                .child(bar(Some(120.0), 14.0, 4.0, 0.6))
                .child(bar(Some(200.0), 14.0, 4.0, 0.4));
            gpui::paint_animation(
                gpui::ElementId::Name("install-skeleton".into()),
                div().w_full().flex().flex_col().gap(px(16.0)).child(field(48.0)).child(field(40.0)).child(card),
                gpui::PaintAnimation::Pulse { duration: std::time::Duration::from_millis(2000), min_opacity: 0.5 },
            )
            .into_any_element()
        } else {
            fields.into_any_element()
        };

        let error_block = failed.then(|| {
            let retry = this.clone();
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .text_size(px(14.0))
                .text_color(Theme::text_secondary())
                .child(s(tr(
                    "store.gui.failed",
                )))
                .child(
                    // React `Button variant="link"`: no underline at rest, underline on hover.
                    div()
                        .id("install-retry")
                        .text_size(px(14.0))
                        .text_color(Theme::text_primary())
                        .cursor_pointer()
                        .hover(|style| style.underline())
                        .child(s(tr("store.retry")))
                        .on_click(move |_, _, cx| {
                            retry.update(cx, |view, cx| view.install_retry(cx));
                        }),
                )
        });

        let can_install = !busy && !loading && !guild_failed && !selected_guild.is_empty() && selected.is_some();
        let submit = this.clone();
        let install_btn = crate::ui::Btn::new("install-submit", tr("store.detail.addToServer"))
            .disabled(!can_install)
            .loading(busy || loading)
            .disabled_reason(if guild_failed {
                tr("store.gui.failed")
            } else if selected_guild.is_empty() {
                tr("store.gui.selectServer")
            } else {
                tr("store.gui.noVersions")
            })
            .on_click(move |_, _, cx| {
                submit.update(cx, |view, cx| view.install_submit(cx));
            });

        let dismiss = this.clone();
        let cancel = this.clone();
        let left = self.consent_left_panel(
            &app_name(app),
            Some(app.description.as_str()),
            app_avatar_url(app).as_deref(),
            &app.tags,
            window,
            cx,
        );
        let narrow = f32::from(window.viewport_size().width) < 768.0;
        let cancel_btn = crate::ui::Btn::new("install-cancel", tr("oauth2.cancel"))
            .kind(crate::ui::BtnKind::Outline)
            .disabled(busy)
            .on_click(move |_, _, cx| {
                cancel.update(cx, |view, cx| view.close_install_dialog(cx));
            });
        let footer = div()
            .mt_auto()
            .pt(px(20.0))
            .border_t_1()
            .border_color(alpha(Theme::border_default(), 0.5))
            .flex()
            .gap(px(12.0))
            .child(div().flex_1().child(cancel_btn))
            .child(div().flex_1().child(install_btn));
        let right = div()
            .flex_1()
            .min_w_0()
            .p(px(if narrow { 24.0 } else { 32.0 }))
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(px(20.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font(crate::theme::inter(FontWeight::SEMIBOLD))
                            .text_color(Theme::text_primary())
                            .child(SharedString::from(crate::i18n::format("store.gui.installTitle", &[("name", &app.name)]))),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(14.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(tr("store.gui.installDescription"))),
                    ),
            )
            .child(
                div()
                    .id("install-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .pb(px(20.0))
                    .child(body)
                    .children(error_block),
            )
            .child(footer);
        Some(
            crate::store_oauth::consent_dialog("install-dialog")
                .dismiss_on_click()
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |view, cx| view.close_install_dialog(cx));
                })
                .child(crate::store_oauth::consent_shell(left, right, narrow, window))
                .into_any_element(),
        )
    }
}

/// React's `<select>`: the kit's Select (its list opens right under the field).
fn install_select_field(
    this: &gpui::Entity<HomeView>,
    kind: &'static str,
    value: &str,
    placeholder: &str,
    options: &[(String, String)],
    _open: bool,
    disabled: bool,
) -> gpui::Div {
    let pick = this.clone();
    let mut select = crate::ui::Select::new(
        SharedString::from(format!("install-{kind}-select")),
        (!value.is_empty() && options.iter().any(|(id, _)| id == value)).then(|| SharedString::from(value.to_owned())),
    )
    .full_width()
    .height(42.0)
    .placeholder(placeholder.to_owned())
    .disabled(disabled || options.is_empty());
    for (id, name) in options {
        select = select.option(id.clone(), name.clone());
    }
    div().w_full().child(select.on_change(move |picked, _, cx| {
        let id = picked.to_string();
        pick.update(cx, |view, cx| view.install_pick(kind, id, cx));
    }))
}

/// A stats-card row: an icon tile + label/desc + a trailing value. React stats rows.
fn stat_row(
    icon_path: &'static str,
    icon_color: gpui::Rgba,
    tile_bg: gpui::Rgba,
    label: String,
    desc: String,
    value: String,
) -> AnyElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(16.0))
        .py(px(12.0))
        .child(
            div()
                .flex_none()
                .size(px(36.0))
                .rounded(px(12.0))
                .flex()
                .items_center()
                .justify_center()
                .bg(tile_bg)
                .child(icon(icon_path, 16.0, icon_color)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(s(label)),
                )
                .child(div().text_size(px(12.0)).text_color(Theme::text_muted()).child(s(desc))),
        )
        .child(
            div()
                .flex_none()
                .text_size(px(16.0))
                .font(crate::theme::inter(FontWeight::BOLD))
                .text_color(Theme::text_primary())
                .child(s(value)),
        )
        .into_any_element()
}

/// A static (non-clickable) info row: icon tile + label + a mono value. React app-id row.
fn info_row_static(icon_path: &'static str, label: String, value: String) -> AnyElement {
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(16.0))
        .py(px(12.0))
        .child(info_icon_tile(
            icon_path,
            jubbio_ui::chip_bg(),
            Theme::text_tertiary(),
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_secondary())
                        .child(s(label)),
                )
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .font_family("Consolas")
                        .text_size(px(12.0))
                        .text_color(Theme::text_muted())
                        .child(s(value)),
                ),
        )
        .into_any_element()
}

/// A 36px rounded icon tile used by the info / report rows.
fn info_icon_tile(icon_path: &'static str, bg: gpui::Rgba, fg: gpui::Rgba) -> AnyElement {
    div()
        .flex_none()
        .size(px(36.0))
        .rounded(px(12.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(bg)
        .child(icon(icon_path, 16.0, fg))
        .into_any_element()
}

/// A section heading (React `h2`): small, semibold, secondary text, 12px bottom margin.
fn section_header(title: String) -> AnyElement {
    div()
        .mb(px(12.0))
        .text_size(px(14.0))
        .font(crate::theme::inter(FontWeight::SEMIBOLD))
        .text_color(Theme::text_secondary())
        .child(s(title))
        .into_any_element()
}

/// A rounded card holding a divided list of rows (the stats / info cards).
fn section_card(rows: Vec<Option<AnyElement>>) -> AnyElement {
    let rows: Vec<AnyElement> = rows.into_iter().flatten().collect();
    let last = rows.len().saturating_sub(1);
    // `flex_shrink_0`: if the page column hands this card a definite height (it can, through the
    // centered flex row), an `overflow_hidden` card shrinks below its rows and clips them instead
    // of the page scrolling. Cards keep their natural height.
    let mut card = div()
        .w_full()
        .flex_shrink_0()
        .relative()
        .rounded(px(16.0))
        .overflow_hidden()
        .bg(alpha(Theme::surface_raised(), 0.5))
        .flex()
        .flex_col()
        .child(crate::ui::raised_fill(16.0));
    for (index, row) in rows.into_iter().enumerate() {
        card = card.child(
            div()
                .w_full()
                .when(index != last, |d| {
                    d.border_b_1().border_color(alpha(Theme::border_default(), 0.5))
                })
                .child(row),
        );
    }
    card.child(crate::ui::raised_edge(16.0)).into_any_element()
}
