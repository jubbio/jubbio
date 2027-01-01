//! Shared OAuth consent for the store and desktop deep links.
pub(crate) mod installations;
mod management;
mod notice;
pub(crate) mod targets;
use crate::{
    app_api::GuildSummary,
    home::{Fetch, HomeView},
    input::{Edited, TextInput},
    rest::developer::{self, OAuth2AuthorizeInfo, OAuth2AuthorizeRequest, OAuth2AuthorizeRequestAction},
    theme::{alpha, tw, Theme},
    ui::{icon, Btn, BtnKind, Dialog},
};
use gpui::{
    div, img, prelude::*, px, AnyElement, AppContext, Context, Entity, FontWeight, ScrollHandle, SharedString, Window,
};

pub(crate) struct StoreOAuth {
    id: u64,
    generation: u64,
    client: String,
    link: Option<crate::os::deep_link::OAuthLink>,
    profile_guilds: Option<Vec<String>>,
    info: Fetch<OAuth2AuthorizeInfo>,
    guilds: Fetch<Vec<GuildSummary>>,
    selected: String,
    query: Entity<TextInput>,
    pending: Option<OAuth2AuthorizeRequestAction>,
    error: Option<notice::Failure>,
    scroll: ScrollHandle,
}
impl StoreOAuth {
    fn scope(&self) -> &str {
        self.link.as_ref().map_or("bot", |link| link.scope.as_str())
    }

    fn needs_guild(&self) -> bool {
        self.scope().split_whitespace().any(|scope| scope == "bot")
    }

    fn authorization_body(&self, approve: bool) -> OAuth2AuthorizeRequest {
        let mut body = request(
            self.client.clone(),
            (approve && self.needs_guild()).then(|| self.selected.clone()),
            approve,
        );
        if let Some(link) = &self.link {
            body.scope = link.scope.clone();
            body.redirect_uri = link.redirect_uri.clone();
            body.state = link.state.clone();
            if approve {
                body.permissions = Some(link.permissions.clone().unwrap_or_else(|| "0".into()));
                body.response_type = link.response_type.clone();
                body.code_challenge = link.code_challenge.clone();
                body.code_challenge_method = link.code_challenge_method.clone();
            }
        }
        body
    }
}
fn tr(key: &'static str) -> String {
    crate::i18n::tr(key).into()
}

// Same options and order as BOT_PERMISSIONS in src/types/developer.ts.
const BOT_PERMISSIONS: &[u64] = &[
    0x8, 0x20, 0x10000000, 0x10, 0x2, 0x4, 0x2000, 0x400, 0x800, 0x4000, 0x8000, 0x40, 0x80000000, 0x100000, 0x200000,
];

pub(crate) fn known_bot_permissions() -> u64 {
    BOT_PERMISSIONS.iter().fold(0, |known, bit| known | bit)
}

fn eligible(guild: &GuildSummary) -> bool {
    guild.is_owner == Some(true)
        || guild
            .permissions
            .as_deref()
            .and_then(|value| value.parse::<u64>().ok())
            .is_some_and(|bits| bits & (8 | 32) != 0)
}
fn request(client: String, guild: Option<String>, approve: bool) -> OAuth2AuthorizeRequest {
    OAuth2AuthorizeRequest {
        client_id: client,
        scope: "bot".into(),
        permissions: approve.then(|| "0".into()),
        guild_id: guild,
        action: if approve {
            OAuth2AuthorizeRequestAction::Approve
        } else {
            OAuth2AuthorizeRequestAction::Deny
        },
        ..Default::default()
    }
}
impl HomeView {
    pub(crate) fn clear_idle_store_oauth_on_navigation(&mut self) {
        if self.bot_consent.as_ref().is_some_and(installations::Consent::can_dismiss) {
            self.bot_consent = None;
        }
        if self.store_oauth.as_ref().is_some_and(|state| state.link.is_none() && state.pending.is_none()) {
            self.store_oauth = None;
        }
    }

    pub(crate) fn oauth_consent_open(&self) -> bool {
        self.bot_consent.as_ref().is_some_and(|state| state.generation == self.realtime.generation)
            || self.store_oauth.as_ref().is_some_and(|state| state.generation == self.realtime.generation)
    }

    pub(crate) fn oauth_link_open(&self, link: &crate::os::deep_link::OAuthLink) -> bool {
        self.oauth_consent_open() && self.store_oauth.as_ref().and_then(|state| state.link.as_ref()) == Some(link)
    }

    pub(crate) fn store_bot_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Fetch::Ready(app)) = self.store_detail.as_ref().map(|s| &s.app) {
            self.bot_install_menu(app.id.clone(), None, window, cx);
        }
    }

    pub(crate) fn open_link_oauth(&mut self, link: crate::os::deep_link::OAuthLink, cx: &mut Context<Self>) {
        self.open_oauth(link.client_id.clone(), Some(link), None, cx);
    }

    fn open_oauth(&mut self, client: String, link: Option<crate::os::deep_link::OAuthLink>, profile_guilds: Option<Vec<String>>, cx: &mut Context<Self>) {
        if self.store_oauth.as_ref().is_some_and(|state| state.pending.is_some()) {
            return;
        }
        self.store_oauth = Some(self.new_store_oauth(client, link, profile_guilds, cx));
        self.load_store_oauth(false, cx);
        cx.notify();
    }
    fn new_store_oauth(&self, client: String, link: Option<crate::os::deep_link::OAuthLink>, profile_guilds: Option<Vec<String>>, cx: &mut Context<Self>) -> StoreOAuth {
        let query = cx.new(|cx| TextInput::new(tr("oauth2.searchServer"), false, cx));
        cx.subscribe(&query, |_, _, _: &Edited, cx| cx.notify()).detach();
        cx.subscribe(&query, |this, _, _: &crate::input::Cancel, cx| {
            this.dismiss_store_oauth(cx)
        })
        .detach();
        let id = self.next_store_oauth_id();
        StoreOAuth {
            id,
            generation: self.realtime.generation,
            client,
            link,
            profile_guilds,
            info: Fetch::Loading,
            guilds: Fetch::Loading,
            selected: String::new(),
            query,
            pending: None,
            error: None,
            scroll: ScrollHandle::new(),
        }
    }
    fn next_store_oauth_id(&self) -> u64 {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }
    fn load_store_oauth(&mut self, guilds_only: bool, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let Some(state) = self.store_oauth.as_mut() else {
            return;
        };
        if state.pending.is_some() {
            return;
        }
        let (id, generation, client) = (state.id, state.generation, state.client.clone());
        let needs_guild = state.needs_guild();
        state.guilds = if needs_guild { Fetch::Loading } else { Fetch::Ready(Vec::new()) };
        if !guilds_only {
            state.info = Fetch::Loading;
        }
        // Independent requests: guild failure must leave app information visible and retryable.
        if needs_guild {
            let guild_session = session.clone();
            let guild_work = cx.background_spawn(async move {
            crate::app_api::AppApi::for_session(guild_session, 0).and_then(|api| api.list_guilds())
        });
        cx.spawn(async move |this, cx| {
            let result = guild_work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation {
                    return;
                }
                let Some(state) = this.store_oauth.as_mut().filter(|state| state.id == id) else {
                    return;
                };
                state.guilds = match result {
                    Ok(rows) => Fetch::Ready(rows.into_iter().filter(eligible)
                        .filter(|g| state.profile_guilds.as_ref().is_none_or(|ids| ids.contains(&g.id))).collect()),
                    Err(error) => Fetch::Failed(error.message),
                };
                cx.notify();
            });
        })
            .detach();
        }
        if !guilds_only {
            let work = cx.background_spawn(async move {
                crate::app_api::AppApi::for_session(session, 0)
                    .and_then(|api| developer::get_oauth2_authorize_info(&api, &client))
            });
            cx.spawn(async move |this, cx| {
                let result = work.await;
                let _ = this.update(cx, |this, cx| {
                    if this.realtime.generation != generation {
                        return;
                    }
                    let Some(state) = this.store_oauth.as_mut().filter(|state| state.id == id) else {
                        return;
                    };
                    state.info = match result {
                        Ok(info) => Fetch::Ready(info),
                        Err(error) => Fetch::Failed(error.message),
                    };
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }
    pub(crate) fn dismiss_store_oauth(&mut self, cx: &mut Context<Self>) {
        if self.store_oauth.as_ref().is_some_and(|state| state.pending.is_some()) {
            return;
        }
        self.store_oauth = None;
        cx.notify();
    }
    fn submit_store_oauth(&mut self, approve: bool, cx: &mut Context<Self>) {
        if !self.store_oauth.as_ref().is_some_and(|state| state.generation == self.realtime.generation && state.pending.is_none()) {
            return;
        }
        if let Some(state) = self.store_oauth.as_ref().filter(|_| approve) {
            let action = if state.needs_guild() { crate::moderation_ui::Action::BotManage } else { crate::moderation_ui::Action::AppManage };
            let guild = state.needs_guild().then(|| state.selected.clone());
            if !self.guard_moderation(action, guild.as_deref(), cx) { return; }
        }
        let Some(session) = self.data().map(|data| data.session.clone()) else {
            return;
        };
        let Some(state) = self.store_oauth.as_mut() else {
            return;
        };
        if approve
            && (!matches!(state.info, Fetch::Ready(_))
                || state.needs_guild()
                    && !matches!(&state.guilds,Fetch::Ready(rows) if rows.iter().any(|guild|guild.id==state.selected)))
        {
            return;
        }
        let (id, generation) = (state.id, state.generation);
        let body = state.authorization_body(approve);
        let callback = body.redirect_uri.as_deref().and_then(crate::os::deep_link::web_callback);
        state.pending = Some(body.action.clone());
        state.error = None;
        let work = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)
                .map_err(|error| notice::Failure::Message(error.message))?;
            developer::submit_oauth2_authorize(&api, &body)
                .map_err(|error| notice::Failure::from_api(&api, body.guild_id.as_deref(), error))
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if this.realtime.generation != generation
                    || !this.store_oauth.as_ref().is_some_and(|state| state.id == id)
                {
                    return;
                }
                match result {
                    Ok(response) => {
                        if let Some(url) = response.redirect_url.as_deref().and_then(crate::os::deep_link::web_callback) {
                            if callback.as_ref().is_some_and(|target| {
                                target.origin() == url.origin() && target.path() == url.path()
                            }) || (callback.is_none() && response.success != Some(true)) {
                                cx.open_url(url.as_str());
                            }
                        }
                        let installed = approve && response.success == Some(true)
                            && this.store_oauth.as_ref().is_some_and(|s| s.needs_guild());
                        this.store_oauth = None;
                        if installed {
                            this.stores.profiles.invalidate_bot_installs();
                            this.ensure_open_profile_sections(cx);
                            this.guild_commands_changed(None, cx);
                        }
                    }
                    Err(error) if approve => {
                        if let Some(state) = this.store_oauth.as_mut() {
                            state.pending = None;
                            state.error = Some(error);
                        }
                    }
                    Err(_) => this.store_oauth = None,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(crate) fn store_oauth_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.store_oauth.as_ref()?;
        if state.generation != self.realtime.generation {
            return None;
        }
        let this = cx.entity();
        let consent_id = state.id;
        let needs_guild = state.needs_guild();
        let requested_scopes: Vec<String> = state.scope().split_whitespace().map(str::to_owned).collect();
        let redirect_host = state.link.as_ref().and_then(|link| link.redirect_uri.as_deref())
            .and_then(crate::os::deep_link::web_callback)
            .and_then(|url| url.host_str().map(str::to_owned));
        let permissions = state.link.as_ref().and_then(|link| link.permissions.clone());
        let dismiss = this.clone();
        let mut dialog = consent_dialog("store-oauth-dialog")
            .dismiss_on_click()
            .on_dismiss(move |_, cx| {
                dismiss.update(cx, |view, cx| view.dismiss_store_oauth(cx));
            });
        let info = match &state.info {
            Fetch::Loading => {
                return Some(
                    dialog
                        .child(
                            div()
                                .py(px(64.0))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(12.0))
                                .child(crate::ui::spinner("oauth-loading", 32.0, Theme::accent_primary()))
                                .child(tr("oauth2.appLoading")),
                        )
                        .into_any_element(),
                )
            }
            Fetch::Failed(error) => {
                let back = this.clone();
                return Some(
                    dialog
                        .child(
                            div()
                                .px(px(24.0))
                                .py(px(64.0))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(16.0))
                                .child(
                                    div()
                                        .text_size(px(14.0))
                                        .text_color(Theme::danger())
                                        .child(error.clone()),
                                )
                                .child(
                                    Btn::new("oauth-back", tr("oauth2.goBack"))
                                        .kind(BtnKind::Secondary)
                                        .on_click(move |_, _, cx| {
                                            back.update(cx, |view, cx| view.dismiss_store_oauth(cx));
                                        }),
                                ),
                        )
                        .into_any_element(),
                );
            }
            Fetch::Ready(info) => info.clone(),
        };
        let (selected, busy, error, query, scroll) = (
            state.selected.clone(),
            state.pending.is_some(),
            state.error.clone(),
            state.query.clone(),
            state.scroll.clone(),
        );
        let guilds = match &state.guilds {
            Fetch::Ready(rows) => rows.clone(),
            _ => Vec::new(),
        };
        let guild_loading = matches!(state.guilds, Fetch::Loading);
        let guild_error = matches!(state.guilds, Fetch::Failed(_));
        let authorizing = state.pending == Some(OAuth2AuthorizeRequestAction::Approve);
        let cancelling = state.pending == Some(OAuth2AuthorizeRequestAction::Deny);
        let chosen = guilds.iter().find(|guild| guild.id == selected);
        let app_avatar = info
            .icon_url
            .clone()
            .or_else(|| info.bot.as_ref().and_then(|bot| bot.avatar_url.clone()));
        let left = self.consent_left_panel(&info.name, info.description.as_deref(), app_avatar.as_deref(), &info.tags, window, cx);
        let narrow: f32 = if f32::from(window.viewport_size().width) < 768.0 { 1.0 } else { 0.0 };
        // the server picker: the kit's Select with a search field in its list, the server pictures and the role hint
        let q = query.read(cx).text().trim().to_lowercase();
        let mut select = crate::ui::Select::new("oauth-server-select", (!selected.is_empty()).then(|| SharedString::from(selected.clone())))
            .full_width()
            .disabled(guild_loading || guild_error || busy)
            .placeholder(tr("oauth2.selectServer"))
            .empty_text(tr(if q.is_empty() { "oauth2.noPermissionServer" } else { "oauth2.serverNotFound" }));
        for guild in guilds.iter().filter(|guild| guild.name.to_lowercase().contains(&q)) {
            let visual = match guild.avatar_url.as_deref().filter(|url| url.starts_with("http")).and_then(|url| self.images.get(url, 32, cx)) {
                Some(image) => crate::ui::SelectLeading::Picture { image, radius: None, size: 32.0 },
                None => crate::ui::SelectLeading::Letter {
                    text: SharedString::from(guild.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()),
                    radius: None,
                    size: 32.0,
                    gradient: false,
                },
            };
            select = select
                .option(guild.id.clone(), guild.name.clone())
                .option_visual(visual)
                .option_hint(tr(if guild.is_owner == Some(true) { "oauth2.owner" } else { "oauth2.admin" }));
        }
        let clear = this.clone();
        let search = div()
            .p(px(8.0))
            .border_b_1()
            .border_color(Theme::border_default())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .rounded(px(8.0))
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .child(icon("icons/lucide-search.svg", 14.0, Theme::text_muted()))
                    .child(div().flex_1().min_w_0().child(query.clone()))
                    .when(!q.is_empty(), |search| {
                        search.child(
                            div()
                                .id("oauth-search-clear")
                                .cursor_pointer()
                                .child(icon("icons/lucide-x.svg", 14.0, Theme::text_muted()))
                                .on_click(move |_, window, cx| {
                                    clear.update(cx, |view, cx| {
                                        if let Some(state) = view.store_oauth.as_mut() {
                                            state.query.update(cx, |input, cx| {
                                                input.set_text("", cx);
                                                input.focus(window);
                                            });
                                            cx.notify();
                                        }
                                    });
                                }),
                        )
                    }),
            );
        let (pick, open_view) = (this.clone(), this.clone());
        let select = select
            .popup_header(search)
            .on_open({
                let query = query.clone();
                move |window, cx| {
                    query.update(cx, |input, _| input.focus(window));
                    open_view.update(cx, |_, cx| cx.notify());
                }
            })
            .on_change(move |value, _, cx| {
                let id = value.to_string();
                pick.update(cx, |view, cx| {
                    if let Some(state) = view.store_oauth.as_mut().filter(|state| state.id == consent_id && state.pending.is_none()) {
                        state.error = None;
                        state.selected = id;
                        state.query.update(cx, |input, cx| input.set_text("", cx));
                        cx.notify();
                    }
                });
            });
        let mut selector = div().relative().flex().flex_col().gap(px(8.0)).child(
            div()
                .text_size(px(12.0))
                .text_color(Theme::text_tertiary())
                .child(tr("oauth2.addToServer")),
        );
        if guild_loading {
            selector = selector.child(crate::ui::spinner("oauth-guilds", 16.0, Theme::text_muted()));
        }
        if guild_error {
            let retry = this.clone();
            selector = selector
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(Theme::danger())
                        .child(tr("oauth2.serversLoadFailed")),
                )
                .child(
                    crate::ui::Link::new("oauth-retry", tr("orientation.retry")).on_click(move |_, _, cx| {
                        retry.update(cx, |view, cx| view.load_store_oauth(true, cx));
                    }),
                );
        }
        selector = selector.child(select);
        let mut scopes = div().flex().flex_col().gap(px(8.0));
        for scope in requested_scopes {
        let key = scope.replace('.', "_");
        let title = crate::i18n::tr_dynamic(&format!("oauth2.scopes.{key}.name")).to_owned();
        let description = crate::i18n::tr_dynamic(&format!("oauth2.scopes.{key}.description"));
        let row = div()
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_default())
            .bg(alpha(Theme::surface_base(), 0.6))
            .px(px(16.0))
            .py(px(12.0))
            .flex()
            .items_start()
            .gap(px(12.0))
            .child(
                div()
                    .size(px(20.0))
                    .rounded_full()
                    .bg(alpha(tw::emerald_500(), 0.15))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("icons/lucide-check.svg", 12.0, tw::emerald_400())),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(Theme::text_secondary())
                            .child(if title.is_empty() { scope } else { title }),
                    )
                    .child(
                        div()
                            .mt(px(2.0))
                            .text_size(px(12.0))
                            .text_color(Theme::text_muted())
                            .child(description),
                    ),
            );
        scopes = scopes.child(row);
        }
        let mask = permissions.as_deref().and_then(|value| value.parse::<u64>().ok()).unwrap_or(0);
        let known_mask = known_bot_permissions();
        let scopes = scopes.children((needs_guild && mask != 0).then(|| {
            div().flex().flex_col().gap(px(8.0)).text_size(px(12.0))
                .text_color(Theme::text_secondary())
                .child(tr("oauth2.botPermissions"))
                .child(div().flex().flex_wrap().gap(px(8.0)).p(px(12.0)).rounded(px(12.0))
                    .border_1().border_color(Theme::border_default())
                    .children(BOT_PERMISSIONS.iter().filter(|bit| mask & **bit != 0).map(|bit| {
                        let label = crate::server_settings_perms::PERMS.iter().find(|perm| perm.bit == *bit).map(crate::server_settings_perms::label).unwrap_or_default();
                        div().w(gpui::relative(0.47)).flex().items_center().gap(px(6.0))
                            .child(icon("icons/lucide-check.svg", 12.0, tw::emerald_400()))
                            .child(label)
                    }))
                    .children((mask & !known_mask != 0).then(|| {
                        div().w_full().text_color(Theme::text_muted()).child(format!(
                            "{}: 0x{:X}",
                            crate::i18n::tr("oauth2.unknownPermissions"),
                            mask & !known_mask
                        ))
                    })))
        }));
        let mut warning_text = div().flex_1().min_w_0().flex().flex_col().child(
            div()
                .w_full()
                .whitespace_normal()
                .line_height(px(18.0))
                .child(tr("oauth2.consent.trustWarning")),
        );
        let mut warning_links = div().mt(px(6.0)).flex().flex_wrap().items_center().gap(px(8.0));
        let mut link_count = 0;
        for (key, url) in [
            ("oauth2.termsOfService", info.terms_of_service_url),
            ("oauth2.privacyPolicy", info.privacy_policy_url),
        ] {
            if let Some(url) = url {
                if reqwest::Url::parse(&url).is_ok_and(|url| matches!(url.scheme(), "http" | "https")) {
                    if link_count > 0 {
                        warning_links = warning_links.child(div().text_color(alpha(tw::amber_400(), 0.5)).child("•"));
                    }
                    link_count += 1;
                    warning_links = warning_links.child(
                        div()
                            .id(key)
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .cursor_pointer()
                            .child(crate::ui::Link::new(key, tr(key)).size(12.0).color(tw::amber_300()))
                            .child(icon("icons/lucide-external-link.svg", 12.0, tw::amber_300()))
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    );
                }
            }
        }
        if link_count > 0 {
            warning_text = warning_text.child(warning_links);
        }
        let warning = div()
            .w_full()
            .min_w_0()
            .flex_none()
            .flex()
            .items_start()
            .gap(px(10.0))
            .px(px(12.0))
            .py(px(10.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(alpha(tw::amber_500(), 0.15))
            .bg(alpha(tw::amber_500(), 0.08))
            .text_size(px(12.0))
            .text_color(alpha(tw::amber_200(), 0.7))
            .child(icon("icons/lucide-triangle-alert.svg", 16.0, tw::amber_400()).mt(px(2.0)))
            .child(warning_text);
        let cancel = this.clone();
        let approve = this.clone();
        let can_approve = !busy && (!needs_guild || !guild_loading && !guild_error && chosen.is_some());
        let footer = div()
            .mt_auto()
            .pt(px(20.0))
            .border_t_1()
            .border_color(alpha(Theme::border_default(), 0.5))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .children(error.map(|error| error.render(consent_id, cx)))
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(
                        div().flex_1().child(
                            Btn::new("oauth-cancel", tr("oauth2.cancel"))
                                .kind(BtnKind::Outline)
                                .loading(cancelling)
                                .disabled(busy)
                                .disabled_reason(tr("oauth2.authorizing"))
                                .on_click(move |_, _, cx| {
                                    cancel.update(cx, |view, cx| view.submit_store_oauth(false, cx));
                                }),
                        ),
                    )
                    .child(
                        div().flex_1().child(
                            Btn::new(
                                "oauth-approve",
                                tr(if authorizing {
                                    "oauth2.authorizing"
                                } else {
                                    "oauth2.authorize"
                                }),
                            )
                            .loading(authorizing)
                            .disabled(!can_approve)
                            .disabled_reason(tr(if authorizing {
                                "oauth2.authorizing"
                            } else if cancelling {
                                "common.loading"
                            } else {
                                "oauth2.selectServerError"
                            }))
                            .on_click(move |_, _, cx| {
                                approve.update(cx, |view, cx| view.submit_store_oauth(true, cx));
                            }),
                        ),
                    ),
            );
        let right = div()
            .flex_1()
            .min_w_0()
            .p(px(if narrow == 0.0 { 32.0 } else { 24.0 }))
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(px(20.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(crate::i18n::format(
                                "oauth2.consent.accessRequest",
                                &[("appName", &info.name)],
                            )),
                    )
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(14.0))
                            .text_color(Theme::text_muted())
                            .child(tr("oauth2.consent.accessDesc")),
                    ),
            )
            .child(
                div()
                    .id("oauth-consent-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .pb(px(20.0))
                    .children(needs_guild.then_some(selector))
                    .child(scopes)
                    .children(redirect_host.map(|host| div().text_size(px(12.0)).text_color(Theme::text_tertiary())
                        .child(crate::i18n::format("oauth2.consent.redirectTo", &[("host", &host)]))))
                    .child(warning),
            )
            .child(footer);
        dialog = dialog.child(consent_shell(left, right, narrow != 0.0, window));
        Some(dialog.into_any_element())
    }
}

/// The two-pane consent layout shared by the OAuth dialog and the store's install dialog: the identity panel on the
/// left (40 %), the form on the right.
pub(crate) fn consent_shell(left: gpui::Div, right: gpui::Div, narrow: bool, window: &Window) -> gpui::Div {
    div()
        .flex()
        .when(narrow, |d| d.flex_col())
        .min_h(px(480.0))
        .max_h(window.viewport_size().height * 0.85)
        .child(left)
        .child(right)
}

/// The consent dialog's `Dialog`: plain card, 16px corners, 896px wide.
pub(crate) fn consent_dialog(id: &'static str) -> Dialog {
    Dialog::new(id).plain().corner_radius(16.0).max_width(896.0)
}

impl HomeView {
    /// The identity panel: logo, picture, name, description, tags and the "you -> app" row.
    pub(crate) fn consent_left_panel(
        &mut self,
        name: &str,
        description: Option<&str>,
        app_avatar: Option<&str>,
        tags: &[String],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let info_name = name.to_owned();
        let user = self.data().map(|data| {
            (
                data.me.avatar_url.clone(),
                data.me.display_name.clone().unwrap_or_else(|| data.me.username.clone()),
            )
        });
        let app_picture = if app_avatar.is_some() {
            self.avatar_shaped(app_avatar, &info_name, 96.0, 32.0, Some(16.0), cx)
        } else {
            div()
                .size(px(96.0))
                .rounded(px(16.0))
                .bg(Theme::surface_inset())
                .flex()
                .items_center()
                .justify_center()
                .child(icon("icons/lucide-bot.svg", 48.0, Theme::text_tertiary()))
                .into_any_element()
        };
        let mut identity = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .py(px(16.0))
            .child(div().mb(px(16.0)).child(app_picture))
            .child(div().text_size(px(20.0)).font_weight(FontWeight::BOLD).text_center().child(info_name.clone()));
        if let Some(description) = description.filter(|text| !text.is_empty()) {
            identity = identity.child(
                div().mt(px(8.0)).max_w(px(300.0)).line_clamp(3).text_size(px(14.0)).text_color(Theme::text_tertiary())
                    .text_center().child(description.to_owned()),
            );
        }
        identity = identity.child(
            div().mt(px(12.0)).flex().flex_wrap().justify_center().gap(px(6.0)).children(tags.iter().take(3).map(|tag| {
                div().px(px(8.0)).py(px(2.0)).rounded_full().bg(jubbio_ui::chip_bg()).text_size(px(12.0))
                    .text_color(Theme::text_tertiary()).child(tag.clone())
            })),
        );
        if let Some((avatar, user_name)) = user {
            let user_avatar = self.avatar(avatar.as_deref(), &user_name, 40.0, 16.0, cx);
            let app_small = self.avatar_shaped(app_avatar, &info_name, 40.0, 16.0, Some(12.0), cx);
            identity = identity
                .child(
                    div().mt(px(24.0)).flex().items_center().gap(px(12.0)).child(user_avatar)
                        .child(icon("icons/lucide-arrow-right.svg", 16.0, Theme::text_muted())).child(app_small),
                )
                .child(
                    div().mt(px(12.0)).text_size(px(12.0)).text_center().text_color(Theme::text_muted())
                        .child(crate::i18n::format("oauth2.consent.continueAs", &[("name", &user_name)])),
                );
        }
        let narrow = f32::from(window.viewport_size().width) < 768.0;
        div()
            .when(!narrow, |d| d.w(gpui::relative(0.4)).border_r_1())
            .when(narrow, |d| d.w_full().border_b_1())
            .flex_none()
            .bg(Theme::surface_base())
            .border_color(Theme::border_default())
            .p(px(if narrow { 24.0 } else { 32.0 }))
            .flex()
            .flex_col()
            .child(div().flex().items_center().gap(px(8.0)).mb(px(32.0)).child(img("icons/jubbio-logo.svg").w(px(24.0)).h(px(24.75))))
            .child(identity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[gpui::test]
    fn launcher_approval_carries_the_registered_callback_and_never_requests_a_guild(cx: &mut gpui::TestAppContext) {
        let server = crate::navigation::SuggestionServer::with_response(crate::navigation::suggestion_response);
        let (view, cx) = crate::navigation::suggestion_fixture(cx, &server);
        view.update(cx, |home, cx| {
            home.open_link_oauth(crate::os::deep_link::OAuthLink {
                client_id: "501".into(),
                scope: "rpc.activities.write".into(),
                redirect_uri: Some("http://127.0.0.1:4411/return".into()),
                permissions: None,
                state: Some("launcher-state".into()),
                response_type: Some("code".into()),
                code_challenge: Some("fixture-challenge".into()),
                code_challenge_method: Some("S256".into()),
            }, cx);
            let state = home.store_oauth.as_ref().unwrap();
            assert!(!state.needs_guild());
            assert!(matches!(&state.guilds, Fetch::Ready(rows) if rows.is_empty()));
            let approve = state.authorization_body(true);
            assert_eq!(approve.scope, "rpc.activities.write");
            assert_eq!(approve.state.as_deref(), Some("launcher-state"));
            assert_eq!(approve.redirect_uri.as_deref(), Some("http://127.0.0.1:4411/return"));
            assert_eq!(approve.code_challenge_method.as_deref(), Some("S256"));
            assert_eq!(approve.code_challenge.as_deref(), Some("fixture-challenge"));
            assert!(approve.guild_id.is_none());
            let deny = state.authorization_body(false);
            assert!(deny.code_challenge.is_none() && deny.permissions.is_none() && deny.guild_id.is_none());
            home.dismiss_store_oauth(cx);
        });
        cx.run_until_parked();
        assert!(!server.saw("/api/v1/guilds"));
    }

    #[test]
    fn store_consent_uses_bot_zero_permissions_and_valid_guild_filter() {
        let body = serde_json::to_value(request("client".into(), Some("guild".into()), true)).unwrap();
        assert_eq!(body["scope"], "bot");
        assert_eq!(body["permissions"], "0");
        assert_eq!(body["action"], "approve");
        assert_eq!(body["guild_id"], "guild");
        assert!(body.get("redirect_uri").is_none());
        let denied = serde_json::to_value(request("client".into(), None, false)).unwrap();
        assert_eq!(denied["action"], "deny");
        assert!(denied.get("guild_id").is_none());
        assert!(denied.get("permissions").is_none());
        for (permissions, owner, expected) in [
            ("0", false, false),
            ("8", false, true),
            ("32", false, true),
            ("9007199254740992", false, false),
            ("bad", false, false),
            ("0", true, true),
        ] {
            assert_eq!(
                eligible(&GuildSummary {
                    permissions: Some(permissions.into()),
                    is_owner: Some(owner),
                    ..Default::default()
                }),
                expected
            );
        }
    }
}
