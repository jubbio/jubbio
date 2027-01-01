//! The "Add server" dialog (`components/app/CreateServerModal.tsx`): opened from the server rail's
//! "+" tile. A four-step flow — a `choose` landing (create / join / from-template cards), then one
//! of:
//!   * `create` — a server-name field, a public/private visibility switch, an advanced "show in
//!     discover" toggle, and the create button (`create_guild`).
//!   * `join`   — an invite link/code field; submitting joins via `join_guild_by_invite_code`.
//!   * `template` — a Jubbio/Discord source pill, a template code/link field that debounce-fetches a
//!     preview (channels/roles/categories counts), a server-name field, and the create button
//!     (`use_template` / `import_discord_template`).
//!
//! React is the single source of truth; Slint is the visual reference. The avatar/icon upload of the
//! web dialog needs a native file picker the desktop client does not have, so — exactly like the
//! Slint client — it is omitted (the backend defaults the icon). On success the new/joined guild is
//! navigated to once it lands in the gateway snapshot (`navigate_to_joined_guild`, shared with the
//! guild-preview join flow).
//!
//! Dialog shell reuses the plain `Dialog` layer pattern of `create_group.rs` / `guild_preview.rs`;
//! Submit actions use the shared UI kit. The form owns its TextInput and Edited subscriptions.
use crate::app_api::AppApi;
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::guilds::{create_guild, CreateGuildPayload};
use crate::rest::invites::join_guild_by_invite_code;
use crate::rest::templates::{get_template_by_code, import_discord_template, use_template};
use crate::rest::types::template::{TemplateResponse, UseTemplatePayload};
use crate::theme::{alpha, tw, Theme};
use crate::ui::dialog::{dialog_description, dialog_title, Dialog};
use crate::ui::{icon, IosSwitch};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, FontWeight, MouseButton, SharedString, Window};

/// The server rejects guild names longer than 64 characters (`MaxGuildNameLength`).
const SERVER_NAME_MAX: usize = 64;
const DIALOG_WIDTH: f32 = 448.0;

/// Which step of the add-server flow is showing (React `ModalStep`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CreateServerStep {
    Choose,
    Create,
    Join,
    Template,
}

/// The template source pill (React `templateSource`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TemplateSource {
    Jubbio,
    Discord,
}

/// Open/close + transient UI state of the add-server dialog.
pub struct CreateServerState {
    pub step: CreateServerStep,

    // ── Create step ──
    pub name: Entity<TextInput>,
    pub name_text: String,
    pub is_public: bool,
    pub show_advanced: bool,
    pub discover_visible: bool,
    pub creating: bool,

    // ── Join step ──
    pub invite: Entity<TextInput>,
    pub invite_text: String,
    pub joining: bool,
    pub join_error: Option<String>,
    join_requirements: Option<crate::rest::guilds::JoinRequirements>,

    // ── Template step ──
    pub template_source: TemplateSource,
    pub code: Entity<TextInput>,
    pub code_text: String,
    pub template_loading: bool,
    pub template_error: Option<String>,
    /// The fetched preview (Jubbio or Discord, normalized to `TemplateResponse` shape fields).
    pub template_data: Option<TemplatePreview>,
    pub template_name: Entity<TextInput>,
    pub template_name_text: String,
    pub template_creating: bool,
    /// Bumped on every code edit / source switch so a stale in-flight fetch is dropped.
    pub template_request: u64,
}

/// A fetched template preview, source-agnostic (React `templateData`).
#[derive(Clone)]
pub struct TemplatePreview {
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub guild_name: String,
    pub channels: usize,
    pub roles: usize,
    pub categories: usize,
    pub source: TemplateSource,
}

impl TemplatePreview {
    fn from_jubbio(data: &TemplateResponse) -> Self {
        let sg = &data.serialized_guild;
        Self {
            code: data.code.clone(),
            name: data.name.clone(),
            description: data.description.clone().filter(|d| !d.is_empty()),
            guild_name: sg.name.clone(),
            channels: sg.channels.len(),
            roles: sg.roles.iter().filter(|r| r.is_default != Some(true)).count(),
            categories: sg.categories.len(),
            source: TemplateSource::Jubbio,
        }
    }

    fn from_discord(data: &crate::rest::templates::DiscordTemplate) -> Self {
        let sg = &data.serialized_guild;
        Self {
            code: data.code.clone(),
            name: data.name.clone(),
            description: None,
            guild_name: sg.name.clone(),
            channels: sg.channels.len(),
            roles: sg.roles.iter().filter(|r| r.is_default != Some(true)).count(),
            categories: sg.categories.len(),
            source: TemplateSource::Discord,
        }
    }
}

/// React `extractInviteCode`: take the last non-empty path segment of a jubbio invite link, else the
/// trimmed raw code.
fn extract_invite_code(input: &str) -> String {
    let trimmed = input.trim();
    if let Some(rest) = trimmed.rsplit('/').next() {
        let rest = rest.split('?').next().unwrap_or(rest).trim();
        if !rest.is_empty() {
            return rest.to_owned();
        }
    }
    trimmed.to_owned()
}

/// React `parseTemplateInput`: pull the code out of a jubbio `.../template/<code>` or Discord
/// `.../template/<code>` link, else the raw code. (Source is explicit via the pill, so this only
/// extracts the code.)
fn extract_template_code(input: &str) -> String {
    let trimmed = input.trim();
    if let Some(rest) = trimmed.rsplit('/').next() {
        let rest = rest.split('?').next().unwrap_or(rest).trim();
        if !rest.is_empty() {
            return rest.to_owned();
        }
    }
    trimmed.to_owned()
}

impl CreateServerState {
    /// `default_name` is the prefilled server name (React `defaultNameWithUser` / `defaultName`),
    /// computed by the caller which already holds `&mut HomeView`.
    pub fn new(default_name: String, cx: &mut Context<HomeView>) -> Self {
        let name = cx.new(|cx| {
            let mut input = TextInput::new(
                SharedString::from(crate::i18n::tr("server.createModal.serverNamePlaceholder")),
                false,
                cx,
            )
            .with_max_len(SERVER_NAME_MAX)
            .with_placeholder_alpha(1.0);
            input.set_text(&default_name, cx);
            input
        });
        let invite = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("server.joinModal.invitePlaceholder"), false, cx).with_placeholder_alpha(1.0)
        });
        let code = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("server.createModal.templateCodePlaceholder"), false, cx)
                .with_placeholder_alpha(1.0)
        });
        let template_name = cx.new(|cx| {
            TextInput::new(
                crate::i18n::tr("server.createModal.templateServerNamePlaceholder"),
                false,
                cx,
            )
            .with_max_len(SERVER_NAME_MAX)
            .with_placeholder_alpha(1.0)
        });

        cx.subscribe(&name, |this, input, _: &Edited, cx| {
            if let Some(state) = this.create_server.as_mut() {
                state.name_text = input.read(cx).text().to_owned();
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&invite, |this, input, _: &Edited, cx| {
            let value = input.read(cx).text().to_owned();
            if let Some(state) = this.create_server.as_mut() {
                state.invite_text = value;
                state.join_error = None;
                state.join_requirements = None;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&code, |this, input, _: &Edited, cx| {
            let value = input.read(cx).text().to_owned();
            this.create_server_code_changed(value, cx);
        })
        .detach();
        cx.subscribe(&template_name, |this, input, _: &Edited, cx| {
            if let Some(state) = this.create_server.as_mut() {
                state.template_name_text = input.read(cx).text().to_owned();
                cx.notify();
            }
        })
        .detach();

        Self {
            step: CreateServerStep::Choose,
            name,
            name_text: default_name,
            is_public: true,
            show_advanced: false,
            discover_visible: true,
            creating: false,
            invite,
            invite_text: String::new(),
            joining: false,
            join_error: None,
            join_requirements: None,
            template_source: TemplateSource::Jubbio,
            code,
            code_text: String::new(),
            template_loading: false,
            template_error: None,
            template_data: None,
            template_name,
            template_name_text: String::new(),
            template_creating: false,
            template_request: 0,
        }
    }
}

impl HomeView {
    /// Opens the add-server dialog on the choose step.
    pub(crate) fn open_create_server(&mut self, cx: &mut Context<Self>) {
        let default_name = {
            let uname = self
                .data()
                .map(|d| d.me.username.trim().to_owned())
                .filter(|s| !s.is_empty());
            let raw = match uname {
                Some(name) => crate::i18n::format("server.createModal.defaultNameWithUser", &[("name", &name)]),
                None => crate::i18n::tr("server.createModal.defaultName").to_owned(),
            };
            raw.chars().take(SERVER_NAME_MAX).collect::<String>()
        };
        self.create_server = Some(CreateServerState::new(default_name, cx));
        cx.notify();
    }

    pub(crate) fn close_create_server(&mut self, cx: &mut Context<Self>) {
        if self.create_server.is_some() {
            self.create_server = None;
            cx.notify();
        }
    }

    fn create_server_goto(&mut self, step: CreateServerStep, cx: &mut Context<Self>) {
        if let Some(state) = self.create_server.as_mut() {
            state.step = step;
            cx.notify();
        }
    }

    // ── Create step ──

    fn create_server_submit(&mut self, cx: &mut Context<Self>) {
        if !self.guard_moderation(crate::moderation_ui::Action::GuildCreate, None, cx) { return; }
        let Some(state) = self.create_server.as_ref() else {
            return;
        };
        let name = state.name_text.trim().to_owned();
        if name.chars().count() < 2 || state.creating {
            return;
        }
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let mut payload = CreateGuildPayload {
            name,
            ..Default::default()
        };
        payload.is_public = Some(state.is_public);
        if state.discover_visible && state.is_public {
            payload.is_discoverable = Some(true);
        }

        if let Some(state) = self.create_server.as_mut() {
            state.creating = true;
        }
        cx.notify();

        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            create_guild(&api, &payload)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(resp) => {
                    if let Some(gateway) = this.gateway.as_ref() {
                        gateway.fresh_snapshot();
                    }
                    let guild_id = resp.guild.id.clone();
                    this.close_create_server(cx);
                    this.navigate_to_joined_guild(guild_id, 0, cx);
                }
                Err(_) => {
                    if let Some(state) = this.create_server.as_mut() {
                        state.creating = false;
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // ── Join step ──

    fn create_server_join(&mut self, cx: &mut Context<Self>) {
        if !self.guard_moderation(crate::moderation_ui::Action::GuildJoin, None, cx) { return; }
        let Some(state) = self.create_server.as_ref() else {
            return;
        };
        let code = extract_invite_code(&state.invite_text);
        if code.is_empty() || state.joining {
            return;
        }
        if self.moderation_requires_guild_check(crate::moderation_ui::Action::GuildJoin) {
            self.close_create_server(cx);
            self.open_invite_modal(code, cx);
            return;
        }
        if self.data().is_none() {
            return;
        }
        let Some(state) = self.create_server.as_mut() else { return };
        state.joining = true;
        state.join_error = None;
        state.join_requirements = None;
        let invite = state.invite.entity_id();
        cx.notify();

        let request = code.clone();
        self.run_in_background(
            move |api| join_guild_by_invite_code(&api, &request),
            move |this, result, cx| {
                let Some(state) = this.create_server.as_mut().filter(|s| s.invite.entity_id() == invite) else {
                    return;
                };
                state.joining = false;
                if extract_invite_code(&state.invite_text) != code || state.step != CreateServerStep::Join {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(resp) if resp.application_required == Some(true) => {
                        this.close_create_server(cx);
                        this.open_invite_result(code, Some(resp), cx);
                    }
                    Ok(resp) => {
                        let guild_id = resp.guild_id.or_else(|| resp.member.map(|m| m.guild_id)).unwrap_or_default();
                        if let Some(gateway) = this.gateway.as_ref() {
                            gateway.fresh_snapshot();
                        }
                        this.close_create_server(cx);
                        if !guild_id.is_empty() {
                            this.navigate_to_joined_guild(guild_id, 0, cx);
                        }
                    }
                    Err(error) => {
                        state.join_requirements = crate::rest::guilds::JoinRequirements::from_error(&error);
                        if state.join_requirements.is_none() {
                            state.join_error = Some(crate::i18n::tr("server.joinModal.inviteInvalid").to_owned());
                        }
                        cx.notify();
                    }
                }
            },
            cx,
        );
    }

    // ── Template step ──

    /// Debounced-equivalent template fetch: React debounces 600ms; here we fetch on edit guarded by a
    /// request counter so a stale response is dropped. (A text edit is already low-frequency.)
    pub(crate) fn create_server_code_changed(&mut self, value: String, cx: &mut Context<Self>) {
        let Some(state) = self.create_server.as_mut() else {
            return;
        };
        state.code_text = value.clone();
        state.template_error = None;
        state.template_data = None;
        state.template_request += 1;
        let request = state.template_request;
        let source = state.template_source;
        let code = extract_template_code(&value);
        if code.is_empty() {
            state.template_loading = false;
            cx.notify();
            return;
        }
        state.template_loading = true;
        cx.notify();

        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            match source {
                TemplateSource::Jubbio => get_template_by_code(&api, &code).map(|d| TemplatePreview::from_jubbio(&d)),
                TemplateSource::Discord => crate::rest::templates::get_discord_template(&api, &code)
                    .map(|d| TemplatePreview::from_discord(&d.template)),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.create_server.as_mut() else {
                    return;
                };
                // Drop a stale response (the code changed while this was in flight).
                if state.template_request != request {
                    return;
                }
                state.template_loading = false;
                match result {
                    Ok(preview) => {
                        let prefill: String = preview.guild_name.chars().take(SERVER_NAME_MAX).collect();
                        state.template_name_text = prefill.clone();
                        let input = state.template_name.clone();
                        state.template_data = Some(preview);
                        input.update(cx, |input, cx| input.set_text(&prefill, cx));
                    }
                    Err(_) => {
                        state.template_error = Some(
                            crate::i18n::tr("template.createModal.fetchError").to_owned(),
                        );
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn create_server_switch_source(&mut self, source: TemplateSource, cx: &mut Context<Self>) {
        if let Some(state) = self.create_server.as_mut() {
            if state.template_source == source {
                return;
            }
            state.template_source = source;
            state.code_text.clear();
            state.template_data = None;
            state.template_error = None;
            state.template_loading = false;
            state.template_request += 1;
            let input = state.code.clone();
            input.update(cx, |input, cx| input.clear(cx));
            cx.notify();
        }
    }

    fn create_server_use_template(&mut self, cx: &mut Context<Self>) {
        if !self.guard_moderation(crate::moderation_ui::Action::GuildCreate, None, cx) { return; }
        let Some(state) = self.create_server.as_ref() else {
            return;
        };
        let Some(preview) = state.template_data.clone() else {
            return;
        };
        let name = state.template_name_text.trim().to_owned();
        if name.chars().count() < 2 || state.template_creating {
            return;
        }
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let code = preview.code.clone();
        let source = preview.source;

        if let Some(state) = self.create_server.as_mut() {
            state.template_creating = true;
        }
        cx.notify();

        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            match source {
                TemplateSource::Jubbio => use_template(&api, &code, &UseTemplatePayload { name }).map(|r| r.guild.id),
                TemplateSource::Discord => import_discord_template(&api, &code, &name).map(|r| r.guild.id),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(guild_id) => {
                    if let Some(gateway) = this.gateway.as_ref() {
                        gateway.fresh_snapshot();
                    }
                    this.close_create_server(cx);
                    if !guild_id.is_empty() {
                        this.navigate_to_joined_guild(guild_id, 0, cx);
                    }
                }
                Err(_) => {
                    if let Some(state) = this.create_server.as_mut() {
                        state.template_creating = false;
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The add-server dialog overlay: `None` when closed.
    pub(crate) fn create_server_layer(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.settings_open() {
            return None;
        }
        let step = self.create_server.as_ref()?.step;
        let this = cx.entity();

        let body = match step {
            CreateServerStep::Choose => self.create_server_choose(cx),
            CreateServerStep::Create => self.create_server_create(cx),
            CreateServerStep::Join => self.create_server_join_step(cx),
            CreateServerStep::Template => self.create_server_template(cx),
        };

        let dismiss = this.clone();
        Some(
            Dialog::new("create-server")
                .plain()
                .max_width(DIALOG_WIDTH)
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |view, cx| view.close_create_server(cx));
                })
                .child(body)
                .into_any_element(),
        )
    }

    /// A back-arrow + title header (steps other than choose).
    fn create_server_header(&self, title: SharedString, desc: SharedString, cx: &mut Context<Self>) -> AnyElement {
        let back = div()
            .id("cs-back")
            .size(px(28.0))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.0))
            .cursor_pointer()
            .bg(alpha(Theme::surface_inset(), 0.4))
            .hover(|s| s.bg(Theme::interactive_muted()))
            .child(icon("icons/lucide-arrow-left.svg", 16.0, Theme::text_tertiary()))
            .on_click(cx.listener(|this, _, _, cx| this.create_server_goto(CreateServerStep::Choose, cx)));
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .p(px(16.0))
            .pr(px(56.0))
            .border_b_1()
            .border_color(Theme::border_subtle())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(back)
                    .child(dialog_title(title, 18.0)),
            )
            .child(dialog_description(desc, 14.0))
            .into_any_element()
    }

    /// Step CHOOSE: create / join cards side by side + a from-template row.
    fn create_server_choose(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let header = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .p(px(16.0))
            .pr(px(56.0))
            .border_b_1()
            .border_color(Theme::border_subtle())
            .child(dialog_title(crate::i18n::tr("server.createModal.chooseTitle"), 18.0))
            .child(dialog_description(
                crate::i18n::tr("server.createModal.chooseDesc"),
                14.0,
            ));

        let create_card = self.create_server_choice_card(
            "cs-choice-create",
            "icons/lucide-plus.svg",
            Theme::accent_primary_text(),
            Theme::accent_subtle(),
            crate::i18n::tr("server.createModal.createOption"),
            crate::i18n::tr("server.createModal.createOptionDesc"),
            CreateServerStep::Create,
            cx,
        );
        let join_card = self.create_server_choice_card(
            "cs-choice-join",
            "icons/solar-link-bold-duotone.svg",
            tw::blue_400(),
            alpha(tw::blue_400(), 0.15),
            crate::i18n::tr("server.joinModal.joinOption"),
            crate::i18n::tr("server.joinModal.joinOptionDesc"),
            CreateServerStep::Join,
            cx,
        );

        let template_row = div()
            .id("cs-choice-template")
            .debug_selector(|| "cs-choice-template".into())
            .mt(px(12.0))
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .p(px(16.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_inset(), 0.4))
            .cursor_pointer()
            .hover(|s| {
                s.bg(alpha(tw::emerald_400(), 0.05))
                    .border_color(alpha(tw::emerald_400(), 0.3))
            })
            .child(
                div()
                    .size(px(40.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(12.0))
                    .bg(alpha(tw::emerald_400(), 0.15))
                    .child(icon("icons/solar-layers-bold-duotone.svg", 20.0, tw::emerald_400())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(crate::i18n::tr("server.createModal.templateOption")),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(15.0))
                            .text_color(Theme::text_muted())
                            .child(crate::i18n::tr("server.createModal.templateOptionDesc")),
                    ),
            )
            .on_click(cx.listener(|this, _, _, cx| this.create_server_goto(CreateServerStep::Template, cx)));

        let grid = div()
            .w_full()
            .min_w_0()
            .flex()
            .gap(px(12.0))
            .child(create_card)
            .child(join_card);

        // Give Taffy the width before it measures the wrapping labels. The plain
        // dialog has 16px viewport gutters and a 1px border on each side.
        let frame_width = DIALOG_WIDTH.min(self.viewport_w - 32.0);
        div()
            .w(px((frame_width - 2.0).max(0.0)))
            .max_w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .px(px(16.0))
                    .py(px(20.0))
                    .flex()
                    .flex_col()
                    .child(grid)
                    .child(template_row),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn create_server_choice_card(
        &self,
        id: &'static str,
        svg: &'static str,
        icon_color: gpui::Rgba,
        icon_bg: gpui::Rgba,
        title: &'static str,
        desc: &'static str,
        step: CreateServerStep,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(id)
            .debug_selector(|| id.into())
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .p(px(20.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_inset(), 0.4))
            .cursor_pointer()
            .hover(|s| s.bg(Theme::interactive_muted()))
            .child(
                div()
                    .size(px(48.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(12.0))
                    .bg(icon_bg)
                    .child(icon(svg, 24.0, icon_color)),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .w_full()
                            .whitespace_normal()
                            .text_center()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_primary())
                            .child(title),
                    )
                    .child(
                        div()
                            .w_full()
                            .whitespace_normal()
                            .text_size(px(11.0))
                            .line_height(px(15.0))
                            .text_center()
                            .text_color(Theme::text_muted())
                            .child(desc),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.create_server_goto(step, cx)))
            .into_any_element()
    }

    /// Step CREATE: server-name field, visibility switch, advanced "show in discover", create button.
    fn create_server_create(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let header = self.create_server_header(
            crate::i18n::tr("server.createModal.title").into(),
            crate::i18n::tr("server.createModal.description").into(),
            cx,
        );

        let name_input = self.create_server.as_ref().map(|s| s.name.clone());
        let name_len = self
            .create_server
            .as_ref()
            .map(|s| s.name_text.chars().count())
            .unwrap_or(0);
        let focus_name = name_input.clone();

        let name_field = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(field_label(crate::i18n::tr("server.createModal.serverName")))
            .child(
                crate::ui::Input::new("cs-name").height(40.0).icon("icons/solar-server-bold-duotone.svg")
                    .when_some(focus_name, |d, input| {
                        d.on_press(move |_, window, cx| input.read(cx).focus(window))
                    })
                    .children(name_input),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(alpha(Theme::text_muted(), 0.6))
                            .child(crate::i18n::tr("server.createModal.serverNameHint")),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                            .text_color(if name_len > SERVER_NAME_MAX - 6 {
                                tw::amber_400()
                            } else {
                                alpha(Theme::text_muted(), 0.7)
                            })
                            .child(SharedString::from(format!("{name_len}/{SERVER_NAME_MAX}"))),
                    ),
            );

        let visibility = self.create_server_visibility(cx);
        let advanced = self.create_server_advanced(cx);

        let policy = div()
            .text_size(px(11.0))
            .text_color(Theme::text_muted())
            .child(crate::i18n::tr("server.createModal.policyNote"));

        let creating = self.create_server.as_ref().is_some_and(|s| s.creating);
        let can_create = name_len >= 2;
        let footer = div()
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_base(), 0.5))
            .child(
                crate::ui::Btn::new("cs-create-btn", crate::i18n::tr("server.createModal.create"))
                    .height(40.0)
                    .disabled(!can_create)
                    .loading(creating)
                    .disabled_reason(crate::i18n::tr("server.createModal.serverNameRequired"))
                    .on_click(cx.listener(|this, _, _, cx| this.create_server_submit(cx))),
            );

        div()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .px(px(16.0))
                    .py(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .child(name_field)
                    .child(visibility)
                    .child(advanced)
                    .child(policy),
            )
            .child(footer)
            .into_any_element()
    }

    /// The public/private visibility switch (React `VisibilitySwitch`, default variant): the whole
    /// row toggles; public is `bg-emerald-500/10` with the globe glyph, private is the surface-inset
    /// row with the lock glyph.
    fn create_server_visibility(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_public = self.create_server.as_ref().is_some_and(|s| s.is_public);
        let sub = if is_public {
            crate::i18n::tr("serverSettings.general.visibilityPublic")
        } else {
            crate::i18n::tr("serverSettings.general.visibilityPrivate")
        };
        div()
            .id("cs-visibility-row")
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .rounded(px(12.0))
            .cursor_pointer()
            .bg(if is_public {
                alpha(tw::emerald_500(), 0.1)
            } else {
                alpha(Theme::surface_inset(), 0.4)
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .min_w_0()
                    .child(if is_public {
                        icon("icons/solar-global-bold-duotone.svg", 24.0, tw::emerald_400())
                    } else {
                        icon("icons/solar-lock-bold-duotone.svg", 24.0, Theme::text_secondary())
                    })
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(alpha(Theme::text_primary(), 0.9))
                                    .child(crate::i18n::tr("serverSettings.general.visibilityLabel")),
                            )
                            .child(div().text_size(px(12.0)).text_color(Theme::text_tertiary()).child(sub)),
                    ),
            )
            .child(
                // The switch mirrors the row state; a click anywhere on the row flips it.
                IosSwitch::new("cs-visibility", is_public),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(state) = this.create_server.as_mut() {
                    state.is_public = !state.is_public;
                    if !state.is_public {
                        state.discover_visible = false;
                    }
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    /// The collapsible "advanced options" block (React `showAdvanced` + "show in discover").
    fn create_server_advanced(&self, cx: &mut Context<Self>) -> AnyElement {
        let (show, is_public, discover) = self
            .create_server
            .as_ref()
            .map(|s| (s.show_advanced, s.is_public, s.discover_visible))
            .unwrap_or((false, true, true));

        let toggle = div()
            .id("cs-advanced-toggle")
            .flex()
            .items_center()
            .gap(px(4.0))
            .cursor_pointer()
            .text_size(px(12.0))
            .text_color(tw::blue_300())
            .hover(|s| s.text_color(tw::blue_400()))
            .child(icon(
                if show {
                    "icons/lucide-chevron-up.svg"
                } else {
                    "icons/lucide-chevron-down.svg"
                },
                12.0,
                tw::blue_300(),
            ))
            .child(crate::i18n::tr(if show {
                "server.createModal.advancedOptions_hide"
            } else {
                "server.createModal.advancedOptions_show"
            }))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(state) = this.create_server.as_mut() {
                    state.show_advanced = !state.show_advanced;
                    cx.notify();
                }
            }));

        let panel = show.then(|| {
            div()
                .p(px(12.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(Theme::border_subtle())
                .bg(alpha(Theme::surface_inset(), 0.4))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .when(!is_public, |d| d.opacity(0.6))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .when(discover && is_public, |d| {
                                    d.child(div().size(px(6.0)).rounded_full().bg(tw::emerald_400()))
                                })
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(Theme::text_secondary())
                                        .child(crate::i18n::tr("server.createModal.discoverVisible")),
                                ),
                        )
                        .child(
                            IosSwitch::new("cs-discover", discover && is_public).on_toggle(cx.listener(
                                |this, _, _, cx| {
                                    if let Some(state) = this.create_server.as_mut() {
                                        if !state.is_public {
                                            return;
                                        }
                                        state.discover_visible = !state.discover_visible;
                                        cx.notify();
                                    }
                                },
                            )),
                        ),
                )
        });

        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(toggle)
            .children(panel)
            .into_any_element()
    }

    /// Step JOIN: invite link/code field + examples + join button.
    fn create_server_join_step(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let header = self.create_server_header(
            crate::i18n::tr("server.joinModal.title").into(),
            crate::i18n::tr("server.joinModal.description").into(),
            cx,
        );

        let invite_input = self.create_server.as_ref().map(|s| s.invite.clone());
        let focus_invite = invite_input.clone();
        let error = self.create_server.as_ref().and_then(|s| s.join_error.clone());
        let notice = self.create_server.as_ref().and_then(|s| s.join_requirements.as_ref());
        let empty = self
            .create_server
            .as_ref()
            .is_some_and(|s| s.invite_text.trim().is_empty());

        let field = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(field_label(crate::i18n::tr("server.joinModal.inviteLink")))
            .child(
                crate::ui::Input::new("cs-invite").height(40.0).icon("icons/solar-link-bold-duotone.svg")
                    .when_some(focus_invite, |d, input| {
                        d.on_press(move |_, window, cx| input.read(cx).focus(window))
                    })
                    .children(invite_input),
            )
            .child(match (notice, error) {
                (Some(notice), _) => notice.panel(cx).into_any_element(),
                (_, Some(msg)) => div()
                    .text_size(px(11.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(tw::red_400())
                    .child(SharedString::from(msg))
                    .into_any_element(),
                _ => div()
                    .text_size(px(11.0))
                    .text_color(alpha(Theme::text_muted(), 0.6))
                    .child(crate::i18n::tr("server.joinModal.inviteHint"))
                    .into_any_element(),
            });

        let examples = empty.then(|| {
            div()
                .p(px(12.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(alpha(tw::blue_500(), 0.15))
                .bg(alpha(tw::blue_500(), 0.05))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(alpha(tw::blue_300(), 0.8))
                        .child(crate::i18n::tr("server.joinModal.examplesTitle")),
                )
                .child(example_row("https://jubbio.com/invite/abc123"))
                .child(example_row("abc123"))
        });

        let joining = self.create_server.as_ref().is_some_and(|s| s.joining);
        let can_join = !empty;
        let footer = div()
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_base(), 0.5))
            .child(
                crate::ui::Btn::new("cs-join-btn", crate::i18n::tr("server.joinModal.join"))
                    .height(40.0)
                    .disabled(!can_join)
                    .loading(joining)
                    .disabled_reason(crate::i18n::tr("server.joinModal.inviteLink"))
                    .on_click(cx.listener(|this, _, _, cx| this.create_server_join(cx))),
            );

        div()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .px(px(16.0))
                    .py(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(field)
                    .children(examples),
            )
            .child(footer)
            .into_any_element()
    }

    /// Step TEMPLATE: source pills, code field, preview card (counts + name), create button.
    fn create_server_template(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let header = self.create_server_header(
            crate::i18n::tr("server.createModal.templateTitle").into(),
            crate::i18n::tr("server.createModal.templateDesc").into(),
            cx,
        );

        let source = self
            .create_server
            .as_ref()
            .map(|s| s.template_source)
            .unwrap_or(TemplateSource::Jubbio);
        let pills = div()
            .flex()
            .flex_wrap()
            .gap(px(6.0))
            .child(source_pill(
                "cs-src-jubbio",
                "icons/solar-layers-bold-duotone.svg",
                "Jubbio",
                source == TemplateSource::Jubbio,
                tw::emerald_400(),
                alpha(tw::emerald_500(), 0.2),
                cx.listener(|this, _, _, cx| this.create_server_switch_source(TemplateSource::Jubbio, cx)),
            ))
            .child(source_pill(
                "cs-src-discord",
                "icons/solar-import-bold-duotone.svg",
                "Discord",
                source == TemplateSource::Discord,
                tw::indigo_500(),
                alpha(tw::indigo_500(), 0.2),
                cx.listener(|this, _, _, cx| this.create_server_switch_source(TemplateSource::Discord, cx)),
            ));
        let source_block = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(field_label(crate::i18n::tr("server.createModal.templateSource")))
            .child(pills);

        let code_input = self.create_server.as_ref().map(|s| s.code.clone());
        let focus_code = code_input.clone();
        let loading = self.create_server.as_ref().is_some_and(|s| s.template_loading);
        let error = self.create_server.as_ref().and_then(|s| s.template_error.clone());
        let code_block = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(field_label(crate::i18n::tr("server.createModal.templateCodeLabel")))
            .child(
                crate::ui::Input::new("cs-code").height(40.0).icon("icons/solar-link-bold-duotone.svg")
                    .when_some(focus_code, |d, input| {
                        d.on_press(move |_, window, cx| input.read(cx).focus(window))
                    })
                    .children(code_input).into_div()
                    .when(loading, |d| {
                        d.child(crate::ui::spinner("cs-code-spin", 16.0, Theme::text_tertiary()))
                    }),
            )
            .child(match error {
                Some(msg) => div()
                    .text_size(px(11.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(tw::red_400())
                    .child(SharedString::from(msg))
                    .into_any_element(),
                None => div()
                    .text_size(px(11.0))
                    .text_color(alpha(Theme::text_muted(), 0.6))
                    .child(crate::i18n::tr("server.createModal.templateCodeHint"))
                    .into_any_element(),
            });

        let preview = self.create_server_template_preview(cx);

        let empty = self
            .create_server
            .as_ref()
            .is_some_and(|s| s.code_text.trim().is_empty());
        let examples = empty.then(|| {
            div()
                .p(px(12.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(alpha(tw::emerald_500(), 0.15))
                .bg(alpha(tw::emerald_500(), 0.05))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(alpha(tw::emerald_400(), 0.8))
                        .child(crate::i18n::tr("server.createModal.templateExamplesTitle")),
                )
                .child(example_row_emerald("https://jubbio.com/template/a1b2c3d4"))
                .child(example_row_emerald("a1b2c3d4"))
        });

        let discord_hint = (source == TemplateSource::Discord).then(|| {
            div()
                .text_size(px(13.0))
                .text_color(Theme::text_muted())
                .child(crate::i18n::tr("orientation.discordImportHint"))
        });

        let has_preview = self.create_server.as_ref().is_some_and(|s| s.template_data.is_some());
        let name_len = self
            .create_server
            .as_ref()
            .map(|s| s.template_name_text.chars().count())
            .unwrap_or(0);
        let creating = self.create_server.as_ref().is_some_and(|s| s.template_creating);
        let can_create = has_preview && name_len >= 2;
        let disabled_reason = if has_preview {
            crate::i18n::tr("server.createModal.serverNameRequired")
        } else {
            crate::i18n::tr("server.createModal.templateNotLoaded")
        };
        let footer = div()
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_base(), 0.5))
            .child(
                crate::ui::Btn::new("cs-template-btn", crate::i18n::tr("server.createModal.templateCreate"))
                    .height(40.0)
                    .disabled(!can_create)
                    .loading(creating)
                    .disabled_reason(disabled_reason)
                    .on_click(cx.listener(|this, _, _, cx| this.create_server_use_template(cx))),
            );

        div()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .px(px(16.0))
                    .py(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(source_block)
                    .children(discord_hint)
                    .child(code_block)
                    .children(preview)
                    .children(examples),
            )
            .child(footer)
            .into_any_element()
    }

    /// The loaded-template preview card (counts + the new server name field).
    fn create_server_template_preview(&mut self, _cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.create_server.as_ref()?;
        if state.template_loading || state.template_error.is_some() {
            return None;
        }
        let preview = state.template_data.clone()?;
        let name_input = state.template_name.clone();
        let focus_name = name_input.clone();

        let stat = |count: usize, label_key: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .px(px(8.0))
                .py(px(2.0))
                .rounded(px(6.0))
                .bg(alpha(tw::emerald_400(), 0.1))
                .text_size(px(11.0))
                .text_color(alpha(tw::emerald_400(), 0.9))
                .child(SharedString::from(format!("{} {}", count, crate::i18n::tr(label_key))))
        };

        Some(
            div()
                .p(px(16.0))
                .rounded(px(12.0))
                .border_1()
                .border_color(alpha(tw::emerald_500(), 0.2))
                .bg(alpha(tw::emerald_500(), 0.05))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            div()
                                .size(px(36.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .bg(alpha(tw::emerald_400(), 0.15))
                                .child(icon("icons/solar-layers-bold-duotone.svg", 18.0, tw::emerald_400())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(14.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_primary())
                                        .child(SharedString::from(preview.name.clone())),
                                )
                                .children(preview.description.clone().map(|d| {
                                    div()
                                        .truncate()
                                        .text_size(px(11.0))
                                        .text_color(Theme::text_muted())
                                        .child(SharedString::from(d))
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(stat(preview.channels, "server.createModal.templateChannels"))
                        .child(stat(preview.roles, "server.createModal.templateRoles"))
                        .child(stat(preview.categories, "server.createModal.templateCategories")),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(field_label(crate::i18n::tr("server.createModal.templateServerName")))
                        .child(
                            div()
                                .id("cs-template-name")
                                .h(px(40.0))
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .px(px(10.0))
                                .rounded(px(8.0))
                                .bg(alpha(Theme::surface_inset(), 0.3))
                                .border_1()
                                .border_color(alpha(tw::emerald_500(), 0.15))
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    focus_name.read(cx).focus(window)
                                })
                                .child(icon("icons/solar-server-bold-duotone.svg", 18.0, Theme::text_muted()))
                                .child(div().flex_1().min_w_0().child(name_input)),
                        ),
                )
                .into_any_element(),
        )
    }
}

/// A uppercase field label (React `.text-[12px] capitalize ... text-text-muted`).
fn field_label(text: &'static str) -> AnyElement {
    crate::ui::Label::new(text).into_div()
        .text_size(px(12.0))
        .text_color(Theme::text_muted())
        .into_any_element()
}

/// One monospaced example row with a leading dot (React join/template examples).
fn example_row(text: &'static str) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(12.0))
        .text_color(Theme::text_muted())
        .child(
            div()
                .size(px(6.0))
                .flex_none()
                .rounded_full()
                .bg(alpha(tw::blue_400(), 0.6)),
        )
        .child(div().font_family("Consolas").child(text))
        .into_any_element()
}

fn example_row_emerald(text: &'static str) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(12.0))
        .text_color(Theme::text_muted())
        .child(
            div()
                .size(px(6.0))
                .flex_none()
                .rounded_full()
                .bg(alpha(tw::emerald_400(), 0.6)),
        )
        .child(div().font_family("Consolas").child(text))
        .into_any_element()
}

/// A template-source pill (React Jubbio/Discord pill buttons).
#[allow(clippy::too_many_arguments)]
fn source_pill(
    id: &'static str,
    svg: &'static str,
    text: &'static str,
    active: bool,
    active_fg: gpui::Rgba,
    active_bg: gpui::Rgba,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let (bg, fg) = if active {
        (active_bg, active_fg)
    } else {
        (alpha(Theme::surface_inset(), 0.5), Theme::text_secondary())
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(6.0))
        .rounded_full()
        .cursor_pointer()
        .bg(bg)
        .when(!active, |d| {
            d.hover(|s| s.bg(Theme::surface_inset()).text_color(Theme::text_primary()))
        })
        .child(icon(svg, 16.0, fg))
        .child(
            div()
                .text_size(px(13.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(fg)
                .child(text),
        )
        .on_click(on_click)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::Fetch;
    use gpui::{size, Modifiers, TestAppContext};

    #[gpui::test]
    fn choices_fit_and_open_their_steps_on_discover_and_store(cx: &mut TestAppContext) {
        cx.update(jubbio_ui::init);
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut view = HomeView::create(cx, false);
            view.bench_start("shell".into(), cx);
            view.bench = None;
            view
        });
        for (store, width) in [(false, 1275.0), (true, 432.0)] {
            cx.simulate_resize(size(px(width), px(775.0)));
            view.update(cx, |view, cx| {
                // Ignore the offline requests so the pages keep rendering cards behind the dialog.
                if store {
                    view.open_store(cx);
                    let page = view.store.as_mut().unwrap();
                    page.epoch += 1;
                    page.apps = Fetch::Ready(vec![Default::default()]);
                } else {
                    view.open_discover(cx);
                    let page = view.discover.as_mut().unwrap();
                    page.epoch += 1;
                    page.guilds = Fetch::Ready(vec![Default::default()]);
                }
                view.open_create_server(cx);
            });
            cx.update(|window, cx| window.draw(cx).clear());
            let dialog = cx.debug_bounds("dialog-card").unwrap();
            let create = cx.debug_bounds("cs-choice-create").unwrap();
            let join = cx.debug_bounds("cs-choice-join").unwrap();
            let template = cx.debug_bounds("cs-choice-template").unwrap();
            assert_eq!(create.size, join.size);
            assert_eq!(create.left(), template.left());
            assert_eq!(join.right(), template.right());
            assert!(dialog.left() < create.left() && create.right() < join.left() && join.right() < dialog.right());
            assert!(create.bottom() < template.top() && template.bottom() < dialog.bottom());

            for (choice, step) in [
                (create, CreateServerStep::Create),
                (join, CreateServerStep::Join),
                (template, CreateServerStep::Template),
            ] {
                cx.simulate_click(choice.center(), Modifiers::none());
                view.update(cx, |view, cx| {
                    assert!(view.create_server.as_ref().is_some_and(|state| state.step == step));
                    view.create_server_goto(CreateServerStep::Choose, cx);
                });
                cx.update(|window, cx| window.draw(cx).clear());
            }
            view.update(cx, HomeView::close_create_server);
        }
    }
}
