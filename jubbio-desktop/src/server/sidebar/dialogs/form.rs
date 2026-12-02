//! The three form dialogs of the channel sidebar, 1:1 with React:
//! `CreateChannelDialog.tsx`, `CreateCategoryDialog.tsx`, `DuplicateChannelDialog.tsx`, and the nested
//! `apps/AppInstallDialog.tsx` that the app channel type opens.
use super::*;
use crate::rest::services::apps::protocol::{AppCapabilityKind, AppManifest};
use crate::theme::tw;
use gpui::{AnyElement, App, FontWeight};

/// (kind, label key, literal label, icon, selected pill background, selected pill text)
fn pill_style(kind: &str) -> (gpui::Rgba, gpui::Rgba) {
    match kind {
        "app" => (alpha(tw::indigo_500(), 0.2), tw::indigo_400()),
        "voice" => (alpha(tw::purple_500(), 0.2), tw::purple_400()),
        "forum" => (alpha(tw::orange_500(), 0.2), tw::orange_400()),
        "rules" => (alpha(tw::amber_500(), 0.2), tw::amber_400()),
        "stream" => (alpha(tw::red_500(), 0.2), tw::red_400()),
        _ => (alpha(tw::green_500(), 0.2), tw::green_400()),
    }
}

fn type_label(kind: &str) -> SharedString {
    SharedString::from(match kind {
        "app" => "Uygulama".to_owned(),
        "stream" => crate::i18n::tr("server.createChannel.types.stream").to_owned(),
        other => crate::i18n::lookup(&format!("server.createChannel.types.{other}")).unwrap_or_default().to_owned(),
    })
}

/// The 20px glyph of the name box for a channel type (`selectOptions[].icon` / the clone dialog's `channelIcon`).
fn type_icon(kind: &str) -> &'static str {
    match kind {
        "app" => "icons/solar-widget-bold-duotone.svg",
        "voice" => "icons/solar-volume-loud-bold-duotone.svg",
        "forum" => "icons/solar-chat-round-bold-duotone.svg",
        "rules" => "icons/solar-shield-bold-duotone.svg",
        "stream" => "icons/solar-clapperboard-play-bold-duotone.svg",
        _ => "icons/lucide-hash.svg",
    }
}

/// `DuplicateChannelDialog` icons: lucide Hash / Volume2 / Megaphone / Radio, solar forum and rules.
fn clone_icon(kind: &str) -> &'static str {
    match kind {
        "voice" => "icons/lucide-volume-2.svg",
        "announcement" => "icons/lucide-megaphone.svg",
        "stage" => "icons/lucide-radio.svg",
        "forum" => "icons/solar-chat-round-bold-duotone.svg",
        "rules" => "icons/solar-shield-bold-duotone.svg",
        _ => "icons/lucide-hash.svg",
    }
}

/// CSS `capitalize`.
fn capitalize(text: &str) -> String {
    text.split(' ')
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or(String::new(), |first| first.to_uppercase().collect::<String>() + chars.as_str())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text-[12px] capitalize tracking-wide text-text-muted font-medium mb-2 block`.
fn section_label(text: impl AsRef<str>) -> AnyElement {
    div()
        .mb(px(8.0))
        .text_size(px(12.0))
        .line_height(px(16.0))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .text_color(Theme::text_muted())
        .child(SharedString::from(capitalize(text.as_ref())))
        .into_any_element()
}

/// The name box (`flex items-center gap-2 rounded-lg bg-surface-inset/30 px-2.5 py-1 ring-1 ring-border-subtle`;
/// the duplicate dialog uses `rounded-xl bg-surface-inset/40 border px-3 py-1.5`).
#[derive(IntoElement)]
struct NameBox {
    id: &'static str,
    input: Entity<TextInput>,
    icon: &'static str,
    icon_size: f32,
    icon_color: gpui::Rgba,
    right: AnyElement,
    clone_style: bool,
}

impl RenderOnce for NameBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focused = self.input.read(cx).is_focused(window);
        let focus = self.input.clone();
        let base = div()
            .id(self.id)
            .relative()
            .w_full()
            .flex()
            .items_center()
            .cursor_text()
            .on_mouse_down(MouseButton::Left, move |_, window, cx| focus.read(cx).focus(window))
            .child(crate::ui::icon(self.icon, self.icon_size, self.icon_color))
            .child(div().flex_1().min_w_0().child(self.input))
            .child(div().flex_none().child(self.right));
        if self.clone_style {
            base.gap(px(4.0))
                .px(px(12.0))
                .py(px(6.0))
                .rounded(px(12.0))
                .bg(alpha(Theme::surface_inset(), 0.4))
                .border_1()
                .border_color(if focused { alpha(Theme::accent_primary(), 0.5) } else { Theme::border_subtle() })
        } else {
            base.h(px(44.0))
                .gap(px(8.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .bg(crate::ui::field_surface::field_background(focused, false))
                .children(crate::ui::field_surface::field_rings(focused, false))
        }
    }
}

impl HomeView {
    fn name_emoji_button(
        &self,
        id: &'static str,
        clone_style: bool,
        input: Entity<TextInput>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.message_ui.emoji_picker.is_some();
        let (side, glyph, radius) = if clone_style { (28.0, 20.0, 4.0) } else { (36.0, 24.0, 8.0) };
        div()
            .id(id)
            .relative()
            .size(px(side))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius))
            .cursor_pointer()
            .child(crate::ui::anchor::probe(id))
            .when(open, |d| d.bg(Theme::accent_subtle()))
            .when(!open, |d| {
                d.hover(move |s| s.bg(if clone_style { alpha(Theme::surface_inset(), 0.5) } else { alpha(Theme::surface_overlay(), 0.6) }))
            })
            .child(crate::ui::icon(
                "icons/solar-emoji-funny-circle-bold.svg",
                glyph,
                if open {
                    Theme::accent_primary_text()
                } else if clone_style {
                    Theme::text_tertiary()
                } else {
                    Theme::text_muted()
                },
            ))
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.message_ui.emoji_picker.is_some() {
                    this.message_ui.emoji_picker = None;
                    cx.notify();
                    return;
                }
                if let Some(anchor) = crate::ui::anchor::bounds(id) {
                    this.open_field_emoji_picker(input.clone(), anchor, cx);
                }
            }))
            .into_any_element()
    }

    /// Whether the submit button is enabled (`isFormValid`).
    pub(super) fn sidebar_form_valid(&self, cx: &App) -> bool {
        let Some(dialog) = self.channel_dialog_ref() else { return false };
        let name = dialog.input.read(cx).text().trim().to_owned();
        let label = if matches!(dialog.operation, Operation::CreateCategory) { crate::i18n::tr("server.createCategory.categoryName") } else { crate::i18n::tr("server.createChannel.channelName") };
        !name.is_empty()
            && crate::rules::validate_general_name(&name, label).is_none()
            && !dialog.busy
            && (!matches!(dialog.operation, Operation::CreateChannel(_))
                || dialog.channel_type != "app"
                || dialog.installation.is_some())
    }

    /// Create channel / create category / duplicate channel.
    pub(super) fn sidebar_form_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(dialog) = self.channel_dialog_ref() else { return None };
        let operation = dialog.operation.clone();
        let busy = dialog.busy;
        let input = dialog.input.clone();
        let selected = dialog.channel_type;
        let private = dialog.private;
        let Some(guild_id) = self.channel_dialog_guild() else { return None };
        let Some(guild) = self.data().and_then(|d| d.guilds.iter().find(|g| g.id == guild_id)) else { return None };
        let creator = guild.is_creator == Some(true);
        let categories = self.known_channels(&guild_id).unwrap_or_default();
        let weak = cx.entity().downgrade();

        let raw = input.read(cx).text().to_owned();
        let trimmed = raw.trim().to_owned();
        let length = raw.encode_utf16().count();
        let is_category = matches!(operation, Operation::CreateCategory);
        let is_clone = matches!(operation, Operation::CloneChannel { .. });
        let error = (!trimmed.is_empty())
            .then(|| crate::rules::validate_general_name(&trimmed, if is_category { crate::i18n::tr("server.createCategory.categoryName") } else { crate::i18n::tr("server.createChannel.channelName") }))
            .flatten();
        let valid = self.sidebar_form_valid(cx);

        let on_dismiss = {
            let weak = weak.clone();
            move |_: &mut Window, cx: &mut App| {
                let _ = weak.update(cx, |this, cx| this.dismiss_sidebar_dialog(cx));
            }
        };

        if is_clone {
            return Some(self.clone_dialog(&operation, input, length, error, valid, busy, on_dismiss, cx));
        }

        // --- header ---------------------------------------------------------------------------------------
        let (title, description) = match &operation {
            Operation::CreateChannel(category) => (
                tr("server.createChannel.title").to_owned(),
                match category.as_ref().filter(|id| !id.trim().is_empty()) {
                    None => tr("server.createChannel.noCategoryInfo").to_owned(),
                    Some(id) => {
                        let name = categories
                            .iter()
                            .find(|c| &c.category_id == id)
                            .map(|c| c.category_name.clone())
                            .filter(|name| !name.is_empty())
                            .unwrap_or_else(|| id.clone());
                        crate::i18n::format("server.createChannel.categoryInfo", &[("name", name.as_str())])
                    }
                },
            ),
            _ => (tr("server.createCategory.title").to_owned(), tr("server.createCategory.description").to_owned()),
        };
        let header = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .px(px(20.0))
            .pt(px(20.0))
            .pb(px(16.0))
            .child(dialog_title(title, 18.0))
            .child(dialog_description(description, 14.0));

        // --- body -----------------------------------------------------------------------------------------
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .px(px(20.0))
            .pb(px(20.0))
            .when(busy, |d| d.opacity(0.6));

        let create_channel = matches!(operation, Operation::CreateChannel(_));
        if create_channel {
            let mut pills = div().flex().flex_wrap().gap(px(6.0));
            for kind in ["app", "text", "voice", "forum", "rules", "stream"] {
                if kind == "stream" && !creator {
                    continue;
                }
                let chosen = kind == selected;
                let (bg, fg) = pill_style(kind);
                pills = pills.child(
                    div()
                        .id(kind)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded_full()
                        .cursor_pointer()
                        .text_size(px(13.0))
                        .line_height(px(19.5))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(if chosen { fg } else { Theme::text_secondary() })
                        .bg(if chosen { bg } else { alpha(Theme::surface_inset(), 0.5) })
                        .when(!chosen, |d| {
                            d.hover(|s| s.bg(Theme::surface_inset()).text_color(Theme::text_primary()))
                        })
                        .child(crate::ui::icon(type_icon(kind), 16.0, if chosen { fg } else { Theme::text_secondary() }))
                        .child(type_label(kind))
                        .on_click(cx.listener(move |this, _, _, cx| this.select_sidebar_channel_type(kind, cx))),
                );
            }
            body = body.child(
                div().child(section_label(tr("server.createChannel.channelType"))).child(pills),
            );
            if selected == "app" {
                body = body.child(self.app_installation_section(cx));
            }
        }

        let (icon_path, placeholder_hint) = if is_category {
            (
                "icons/solar-folder-bold-duotone.svg",
                crate::i18n::tr("server.createCategory.hint"),
            )
        } else {
            (
                type_icon(selected),
                crate::i18n::tr("server.createChannel.channelNameHint"),
            )
        };
        let emoji = (!is_category).then(|| self.name_emoji_button("channel-sidebar-emoji", false, input.clone(), cx));
        let name_box = NameBox {
            id: "channel-sidebar-name",
            input: input.clone(),
            icon: icon_path,
            icon_size: 20.0,
            icon_color: Theme::text_muted(),
            right: emoji.unwrap_or_else(|| div().into_any_element()),
            clone_style: false,
        };
        body = body.child(
            div()
                .child(section_label(tr(if is_category {
                    "server.createCategory.categoryName"
                } else {
                    "server.createChannel.channelName"
                })))
                .child(name_box.into_any_element())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .mt(px(8.0))
                        .px(px(2.0))
                        .text_size(px(11.0))
                        .line_height(px(16.5))
                        .child(match error.clone() {
                            Some(error) => div()
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(tw::red_400())
                                .child(SharedString::from(error)),
                            None => div().text_color(alpha(Theme::text_muted(), 0.6)).child(placeholder_hint),
                        })
                        .child(
                            div()
                                .font(crate::theme::tabular(crate::theme::inter(FontWeight::MEDIUM)))
                                .text_color(if length > 45 { tw::amber_400() } else { alpha(Theme::text_muted(), 0.7) })
                                .child(SharedString::from(format!("{length}/50"))),
                        ),
                ),
        );

        if create_channel && selected != "stage" {
            let visibility_weak = weak.clone();
            body = body.child(
                jubbio_ui::VisibilitySwitch::new(
                    "channel-sidebar-visibility",
                    !private,
                    tr("server.createChannel.visibility"),
                    tr("server.createChannel.publicChannel"),
                    tr("server.createChannel.privateChannel"),
                )
                .on_change(move |public: &bool, _, cx| {
                    let public = *public;
                    let _ = visibility_weak.update(cx, |this, cx| {
                        if let Some(dialog) = this.channel_dialog_mut().filter(|d| !d.busy) {
                            dialog.private = !public;
                            cx.notify();
                        }
                    });
                }),
            );
        }

        // --- footer ---------------------------------------------------------------------------------------
        let confirm_key = if is_category { "server.createCategory.create" } else { "server.createChannel.create" };
        let reason = if trimmed.is_empty() {
            Some(tr(if is_category {
                "server.createCategory.enterCategoryName"
            } else {
                "server.createChannel.enterChannelName"
            })
            .to_owned())
        } else {
            error
        };
        let mut confirm = crate::ui::Btn::new("channel-sidebar-confirm", tr(confirm_key))
            .loading(busy)
            .disabled(!valid)
            .on_click(cx.listener(|this, _, _, cx| this.submit_sidebar_dialog(cx)));
        if let Some(reason) = reason {
            confirm = confirm.disabled_reason(reason);
        }
        let footer = div()
            .flex()
            .gap(px(12.0))
            .px(px(20.0))
            .py(px(16.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_base(), 0.5))
            .child(div().flex_1().min_w_0().child(confirm));

        let main = Dialog::new("channel-sidebar-dialog")
            .max_width(if create_channel { 512.0 } else { 448.0 })
            .on_dismiss(on_dismiss)
            .child(div().flex().flex_col().child(header).child(body).child(footer));
        Some(main.into_any_element())
    }

    /// `DuplicateChannelDialog`: a transparent content with its own card, no close button, two buttons.
    #[allow(clippy::too_many_arguments)]
    fn clone_dialog(
        &mut self,
        operation: &Operation,
        input: Entity<TextInput>,
        length: usize,
        error: Option<String>,
        valid: bool,
        busy: bool,
        on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Operation::CloneChannel { name, kind, .. } = operation else { return div().into_any_element() };
        let emoji = self.name_emoji_button("channel-clone-emoji", true, input.clone(), cx);
        let header = div()
            .flex_none()
            .px(px(16.0))
            .py(px(16.0))
            .border_b_1()
            .border_color(Theme::border_subtle())
            .child(dialog_title(tr("server.duplicateChannel.title"), 18.0))
            .child(
                div()
                    .mt(px(2.0))
                    .text_size(px(14.0))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(crate::i18n::format(
                        "server.duplicateChannel.description",
                        &[("name", name.as_str())],
                    ))),
            );
        let mut fields = div()
            .flex()
            .flex_col()
            .w_full()
            .child(
                div()
                    .mb(px(4.0))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(Theme::text_tertiary())
                    .child(tr("server.duplicateChannel.copyChannelName")),
            )
            .child(NameBox {
                id: "channel-clone-name",
                input,
                icon: clone_icon(kind),
                icon_size: 16.0,
                icon_color: Theme::text_tertiary(),
                right: emoji,
                clone_style: true,
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .mt(px(2.0))
                    .text_size(px(11.0))
                    .line_height(px(16.5))
                    .font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL)))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(format!("{length}/50"))),
            );
        if let Some(error) = error {
            fields = fields.child(
                div()
                    .mt(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(alpha(tw::red_500(), 0.1))
                    .border_1()
                    .border_color(alpha(tw::red_500(), 0.2))
                    .text_size(px(12.0))
                    .text_color(tw::red_400())
                    .child(div().size(px(6.0)).flex_none().rounded_full().bg(tw::red_400()))
                    .child(SharedString::from(error)),
            );
        }
        let cancel = div()
            .id("channel-clone-cancel")
            .flex_1()
            .h(px(40.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.0))
            .bg(alpha(Theme::surface_inset(), 0.4))
            .text_size(px(14.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_secondary())
            .when(busy, |d| d.opacity(0.5))
            .when(!busy, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(Theme::interactive_muted()))
                    .on_click(cx.listener(|this, _, _, cx| this.dismiss_sidebar_dialog(cx)))
            })
            .child(tr("server.duplicateChannel.cancel"));
        let confirm = div()
            .id("channel-clone-confirm")
            .flex_1()
            .h(px(40.0))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.0))
            .rounded(px(12.0))
            .bg(Theme::accent_primary())
            .text_size(px(14.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::on_accent_button())
            .when(!valid, |d| d.opacity(0.5))
            .when(valid, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(alpha(Theme::accent_primary(), 0.9)))
                    .on_click(cx.listener(|this, _, _, cx| this.submit_sidebar_dialog(cx)))
            })
            .when(busy, |d| {
                d.child(crate::ui::spinner("channel-clone-spinner", 16.0, Theme::on_accent_button()))
                    .child(tr("server.duplicateChannel.duplicating"))
            })
            .when(!busy, |d| d.child(tr("server.duplicateChannel.duplicate")));
        let body = div()
            .flex()
            .flex_col()
            .px(px(16.0))
            .pt(px(16.0))
            .when(busy, |d| d.opacity(0.6))
            .child(fields)
            .child(
                div()
                    .mt(px(24.0))
                    .mx(px(-16.0))
                    .px(px(16.0))
                    .pt(px(16.0))
                    .pb(px(20.0))
                    .border_t_1()
                    .border_color(Theme::border_subtle())
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(cancel)
                    .child(confirm),
            );
        Dialog::new("channel-sidebar-dialog")
            .max_width(448.0)
            .show_close(false)
            .on_dismiss(on_dismiss)
            .child(div().flex().flex_col().child(header).child(body))
            .into_any_element()
    }

    /// The app picker of the create-channel dialog (`channelType === 'app'`).
    fn app_installation_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(dialog) = self.channel_dialog_ref() else { return div().into_any_element() };
        let mut section = div().child(section_label(crate::i18n::tr("channelDialog.appSection")));
        let apps = match &dialog.installations {
            Some(Fetch::Ready(apps)) => apps.as_slice(),
            _ => &[],
        };
        if let Some(Fetch::Failed(_)) = &dialog.installations {
            return section
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(10.0))
                        .rounded(px(8.0))
                        .bg(alpha(tw::red_500(), 0.1))
                        .border_1()
                        .border_color(alpha(tw::red_500(), 0.2))
                        .text_size(px(13.0))
                        .text_color(tw::red_400())
                        .child(crate::i18n::tr("channelDialog.appsLoadFailed")),
                )
                .into_any_element();
        }
        let trigger = |cx: &mut Context<Self>| {
            div()
                .id("channel-app-install-open")
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor_pointer()
                .text_size(px(12.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .text_color(Theme::accent_primary())
                .hover(|s| s.text_color(Theme::accent_primary_hover()))
                .child(crate::i18n::tr("apps.installNew"))
                .child(crate::ui::icon("icons/lucide-arrow-right.svg", 14.0, Theme::accent_primary()))
                .on_click(cx.listener(|this, _, window, cx| this.open_app_install_dialog(window, cx)))
        };
        if apps.is_empty() {
            return section
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .px(px(12.0))
                        .py(px(16.0))
                        .rounded(px(8.0))
                        .bg(alpha(Theme::surface_inset(), 0.3))
                        .border_1()
                        .border_color(Theme::border_subtle())
                        .child(crate::ui::icon(
                            "icons/solar-box-minimalistic-bold-duotone.svg",
                            32.0,
                            alpha(Theme::text_muted(), 0.5),
                        ))
                        .child(
                            div()
                                .mt(px(8.0))
                                .text_size(px(13.0))
                                .text_color(Theme::text_muted())
                                .child(crate::i18n::tr("channelDialog.noApps")),
                        )
                        .child(div().mt(px(12.0)).child(trigger(cx))),
                )
                .into_any_element();
        }
        let mut list = div().id("channel-app-installations").max_h(px(300.0)).overflow_y_scroll().flex().flex_col().gap(px(6.0));
        for app in apps {
            let choice = (app.id.clone(), app.version.clone());
            let chosen = dialog.installation.as_ref() == Some(&choice);
            let label = app.application_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| format!("App {}", app.application_id));
            let subtitle = format!(
                "{}v{}",
                if app.provider.as_deref() == Some("jubbio") { "Jubbio · Kurulum gerektirmez · " } else { "" },
                app.version
            );
            list = list.child(
                div()
                    .id(SharedString::from(app.id.clone()))
                    .flex_none()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .border_1()
                    .border_color(if chosen { alpha(Theme::accent_primary(), 0.4) } else { Theme::border_subtle() })
                    .bg(if chosen { alpha(Theme::accent_primary(), 0.15) } else { alpha(Theme::surface_inset(), 0.3) })
                    .when(!chosen, |d| d.hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5))))
                    .child(
                        div()
                            .size(px(36.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(8.0))
                            .bg(if chosen { alpha(Theme::accent_primary(), 0.2) } else { alpha(Theme::surface_overlay(), 0.6) })
                            .child(crate::ui::icon(
                                "icons/solar-widget-bold-duotone.svg",
                                20.0,
                                if chosen { Theme::accent_primary() } else { Theme::text_muted() },
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(if chosen { Theme::text_primary() } else { Theme::text_secondary() })
                                    .child(SharedString::from(label)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(subtitle)),
                            ),
                    )
                    .when(chosen, |d| d.child(crate::ui::icon("icons/solar-check-circle-bold.svg", 20.0, Theme::accent_primary())))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(dialog) = this.channel_dialog_mut().filter(|d| !d.busy) {
                            dialog.installation = Some(choice.clone());
                            cx.notify();
                        }
                    })),
            );
        }
        section = section.child(list).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .mt(px(10.0))
                .px(px(2.0))
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(alpha(Theme::text_muted(), 0.6))
                        .child(crate::i18n::tr("server.createChannel.appBindingHint")),
                )
                .child(trigger(cx)),
        );
        section.into_any_element()
    }
}

// --- AppInstallDialog -----------------------------------------------------------------------------------

pub(crate) struct InstallDialog {
    id_input: Entity<TextInput>,
    versions: Vec<(String, AppManifest)>,
    version: String,
    caps: Vec<AppCapabilityKind>,
    error: String,
    busy: bool,
}

fn capability_label(cap: &AppCapabilityKind) -> Option<(&'static str, &'static str)> {
    Some(match cap {
        AppCapabilityKind::Rooms => (crate::i18n::tr("store.gui.capabilities.rooms"), "icons/solar-users-group-rounded-bold-duotone.svg"),
        AppCapabilityKind::Documents => (crate::i18n::tr("store.gui.capabilities.documents"), "icons/solar-document-bold-duotone.svg"),
        AppCapabilityKind::Jobs => (crate::i18n::tr("store.gui.capabilities.jobs"), "icons/solar-alarm-bold-duotone.svg"),
        AppCapabilityKind::Notifications => (crate::i18n::tr("store.gui.capabilities.notifications"), "icons/solar-bell-bold-duotone.svg"),
        AppCapabilityKind::Voice => (crate::i18n::tr("store.gui.capabilities.voice"), "icons/solar-microphone-bold-duotone.svg"),
        AppCapabilityKind::Other => return None,
    })
}

fn capability_key(cap: &AppCapabilityKind) -> &'static str {
    match cap {
        AppCapabilityKind::Rooms => "rooms",
        AppCapabilityKind::Documents => "documents",
        AppCapabilityKind::Notifications => "notifications",
        AppCapabilityKind::Jobs => "jobs",
        AppCapabilityKind::Voice => "voice",
        AppCapabilityKind::Other => "",
    }
}

impl HomeView {
    fn install_state(&mut self) -> Option<&mut InstallDialog> {
        self.channel_dialog_mut()?.install.as_mut()
    }

    pub(super) fn open_app_install_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("apps.appIdPlaceholder"), false, cx)
        });
        cx.subscribe(&input, |this, _, _: &crate::input::Edited, cx| {
            if let Some(state) = this.install_state() {
                state.versions.clear();
                state.version.clear();
                state.error.clear();
            }
            cx.notify();
        })
        .detach();
        input.read(cx).focus(window);
        if let Some(dialog) = self.channel_dialog_mut() {
            dialog.install = Some(InstallDialog {
                id_input: input,
                versions: Vec::new(),
                version: String::new(),
                caps: Vec::new(),
                error: String::new(),
                busy: false,
            });
        }
        cx.notify();
    }

    fn close_app_install_dialog(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = self.channel_dialog_mut() {
            if dialog.install.as_ref().is_some_and(|i| !i.busy) {
                dialog.install = None;
                cx.notify();
            }
        }
    }

    /// "Getir": loads the published versions of the application id.
    fn load_app_versions(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.install_state() else { return };
        let id = state.id_input.read(cx).text().trim().to_owned();
        let valid = !id.starts_with('0') && !id.is_empty() && id.len() <= 20 && id.chars().all(|c| c.is_ascii_digit());
        if !valid {
            state.error = crate::i18n::tr("channelDialog.invalidAppId").to_owned();
            cx.notify();
            return;
        }
        state.busy = true;
        state.error.clear();
        cx.notify();
        let key = state.id_input.entity_id();
        self.run_in_background(
            move |api| crate::rest::apps::versions(&api, &id),
            move |this, result, cx| {
                let matches = |this: &mut Self| this.install_state().is_some_and(|s| s.id_input.entity_id() == key);
                if !matches(this) {
                    return;
                }
                let Some(state) = this.install_state() else { return };
                state.busy = false;
                match result {
                    Ok(rows) => {
                        state.versions = rows.data.into_iter().map(|row| (row.version, row.manifest)).collect();
                        state.version = state.versions.first().map(|v| v.0.clone()).unwrap_or_default();
                        state.caps = state.versions.first().map(|v| v.1.capabilities.clone()).unwrap_or_default();
                        if state.versions.is_empty() {
                            state.error = crate::i18n::tr("channelDialog.noVersions").to_owned();
                        }
                    }
                    Err(_) => state.error = crate::i18n::tr("store.detail.appNotFound").to_owned(),
                }
                cx.notify();
            },
            cx,
        );
    }

    /// "İzin Ver ve Kur".
    fn install_app(&mut self, cx: &mut Context<Self>) {
        let Some(guild) = self.channel_dialog_guild() else { return };
        if !self.guard_moderation(crate::moderation_ui::Action::AppManage, Some(&guild), cx) { return; }
        let Some(state) = self.install_state() else { return };
        if state.busy || !state.versions.iter().any(|v| v.0 == state.version) {
            return;
        }
        let id = state.id_input.read(cx).text().trim().to_owned();
        let version = state.version.clone();
        let caps: Vec<String> = state.caps.iter().map(|c| capability_key(c).to_owned()).collect();
        state.busy = true;
        state.error.clear();
        cx.notify();
        let key = state.id_input.entity_id();
        self.run_in_background(
            move |api| crate::rest::apps::install(&api, &guild, &id, &version, &caps),
            move |this, result, cx| {
                let Some(dialog) = this.channel_dialog_mut() else { return };
                let Some(state) = dialog.install.as_mut().filter(|s| s.id_input.entity_id() == key) else { return };
                state.busy = false;
                match result {
                    Ok(row) => {
                        let row = row.data;
                        let installed = crate::app_api::AppInstallation {
                            id: row.id,
                            application_id: row.application_id,
                            version: row.version,
                            provider: row.provider,
                            builtin_slug: row.builtin_slug,
                            application_name: Some(row.application_name),
                        };
                        let choice = (installed.id.clone(), installed.version.clone());
                        let mut rows = match dialog.installations.take() {
                            Some(Fetch::Ready(rows)) => rows,
                            _ => Vec::new(),
                        };
                        rows.retain(|r| r.id != installed.id);
                        rows.insert(0, installed);
                        dialog.installations = Some(Fetch::Ready(rows));
                        dialog.installation = Some(choice);
                        dialog.install = None;
                    }
                    Err(_) => state.error = crate::i18n::tr("channelDialog.installFailed").to_owned(),
                }
                cx.notify();
            },
            cx,
        );
    }

    /// `AppInstallDialog`'s own dialog (`sm:max-w-md`, above the create-channel dialog).
    pub(crate) fn app_install_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.channel_dialog_ref()?.install.as_ref()?;
        let busy = state.busy;
        let input = state.id_input.clone();
        let has_id = !input.read(cx).text().trim().is_empty();
        let selected = state.versions.iter().find(|v| v.0 == state.version).cloned();
        let versions: Vec<String> = state.versions.iter().map(|v| v.0.clone()).collect();
        let current = state.version.clone();
        let caps = state.caps.clone();
        let error = state.error.clone();
        let weak = cx.entity().downgrade();

        let header = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .px(px(20.0))
            .pt(px(20.0))
            .pb(px(16.0))
            .child(dialog_title(crate::i18n::tr("apps.installTitle"), 18.0))
            .child(dialog_description(crate::i18n::tr("channelDialog.installSubtitle"), 14.0));

        let fetch = div()
            .id("app-install-fetch")
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(6.0))
            .bg(alpha(Theme::surface_overlay(), 0.8))
            .text_size(px(13.0))
            .font(crate::theme::inter(FontWeight::MEDIUM))
            .text_color(Theme::text_secondary())
            .when(busy || !has_id, |d| d.opacity(0.5))
            .when(!busy && has_id, |d| {
                d.cursor_pointer()
                    .hover(|s| s.bg(Theme::surface_overlay()).text_color(Theme::text_primary()))
                    .on_click(cx.listener(|this, _, _, cx| this.load_app_versions(cx)))
            })
            .child(crate::i18n::tr("apps.fetchVersions"));

        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .px(px(20.0))
            .pb(px(20.0))
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(Theme::text_muted())
                    .child(crate::i18n::tr("channelDialog.builtinsNote")),
            )
            .child(
                div()
                    .child(section_label(crate::i18n::tr("apps.customApp")))
                    .child(
                        crate::ui::Field::new("app-install-id", &input)
                            .box_height(48.0)
                            .right(fetch),
                    ),
            );

        if versions.len() > 1 {
            let mut chips = div().flex().flex_wrap().gap(px(6.0));
            for version in versions {
                let chosen = version == current;
                let pick = version.clone();
                chips = chips.child(
                    div()
                        .id(SharedString::from(format!("app-version-{version}")))
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded_full()
                        .cursor_pointer()
                        .text_size(px(13.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(if chosen { Theme::accent_primary() } else { Theme::text_secondary() })
                        .bg(if chosen { alpha(Theme::accent_primary(), 0.2) } else { alpha(Theme::surface_inset(), 0.5) })
                        .when(!chosen, |d| d.hover(|s| s.bg(Theme::surface_inset()).text_color(Theme::text_primary())))
                        .child(SharedString::from(format!("v{version}")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(state) = this.install_state() {
                                if let Some(row) = state.versions.iter().find(|v| v.0 == pick) {
                                    state.caps = row.1.capabilities.clone();
                                }
                                state.version = pick.clone();
                                cx.notify();
                            }
                        })),
                );
            }
            body = body.child(div().child(section_label(crate::i18n::tr("apps.version"))).child(chips));
        }

        if let Some((version, manifest)) = &selected {
            let mut card = div()
                .flex()
                .flex_col()
                .rounded(px(8.0))
                .bg(alpha(Theme::surface_inset(), 0.3))
                .border_1()
                .border_color(Theme::border_subtle())
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(10.0))
                        .border_b_1()
                        .border_color(Theme::border_subtle())
                        .bg(alpha(Theme::surface_overlay(), 0.3))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .size(px(32.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(8.0))
                                .bg(alpha(Theme::accent_primary(), 0.15))
                                .child(crate::ui::icon("icons/solar-widget-bold-duotone.svg", 16.0, Theme::accent_primary())),
                        )
                        .child(
                            div()
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font(crate::theme::inter(FontWeight::MEDIUM))
                                        .text_color(Theme::text_primary())
                                        .child(SharedString::from(manifest.name.clone())),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(Theme::text_muted())
                                        .child(SharedString::from(format!("v{version}"))),
                                ),
                        ),
                );
            let known: Vec<AppCapabilityKind> =
                manifest.capabilities.iter().filter(|c| capability_label(c).is_some()).cloned().collect();
            if !known.is_empty() {
                let mut list = div().px(px(12.0)).py(px(10.0)).flex().flex_col().gap(px(6.0)).child(
                    div()
                        .text_size(px(11.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(crate::i18n::tr("apps.permissions").to_uppercase())),
                );
                for cap in known {
                    let (label, glyph) = capability_label(&cap).expect("known");
                    let enabled = caps.contains(&cap);
                    let toggle = cap.clone();
                    list = list.child(
                        div()
                            .id(SharedString::from(format!("app-cap-{}", capability_key(&cap))))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(px(6.0))
                            .cursor_pointer()
                            .when(enabled, |d| d.bg(alpha(Theme::accent_primary(), 0.1)))
                            .when(!enabled, |d| d.hover(|s| s.bg(alpha(Theme::surface_overlay(), 0.5))))
                            .child(
                                div()
                                    .size(px(16.0))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(4.0))
                                    .when(enabled, |d| {
                                        d.bg(Theme::accent_primary())
                                            .child(crate::ui::icon("icons/solar-check-read-linear.svg", 12.0, tw::white()))
                                    })
                                    .when(!enabled, |d| {
                                        d.bg(Theme::surface_inset()).border_1().border_color(Theme::border_default())
                                    }),
                            )
                            .child(crate::ui::icon(glyph, 16.0, if enabled { Theme::accent_primary() } else { Theme::text_muted() }))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(if enabled { Theme::text_primary() } else { Theme::text_secondary() })
                                    .child(label),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(state) = this.install_state() {
                                    if state.caps.contains(&toggle) {
                                        state.caps.retain(|c| c != &toggle);
                                    } else {
                                        state.caps.push(toggle.clone());
                                    }
                                    cx.notify();
                                }
                            })),
                    );
                }
                card = card.child(list);
            }
            if !manifest.network_origins.is_empty() {
                let mut origins = div().flex().flex_wrap().gap(px(4.0));
                for origin in &manifest.network_origins {
                    origins = origins.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded(px(4.0))
                            .bg(alpha(Theme::surface_overlay(), 0.5))
                            .text_size(px(11.0))
                            .text_color(Theme::text_muted())
                            .child(crate::ui::icon("icons/solar-global-bold.svg", 12.0, Theme::text_muted()))
                            .child(SharedString::from(origin.clone())),
                    );
                }
                card = card.child(
                    div()
                        .px(px(12.0))
                        .py(px(10.0))
                        .border_t_1()
                        .border_color(Theme::border_subtle())
                        .child(
                            div()
                                .mb(px(6.0))
                                .text_size(px(11.0))
                                .font(crate::theme::inter(FontWeight::MEDIUM))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(crate::i18n::tr("apps.networkAccess").to_uppercase())),
                        )
                        .child(origins),
                );
            }
            body = body.child(card);
        }

        if !error.is_empty() {
            body = body.child(
                div()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(alpha(tw::red_500(), 0.1))
                    .border_1()
                    .border_color(alpha(tw::red_500(), 0.2))
                    .text_size(px(13.0))
                    .text_color(tw::red_400())
                    .child(SharedString::from(error)),
            );
        }

        let mut confirm = crate::ui::Btn::new("app-install-confirm", crate::i18n::tr("apps.installButton"))
            .loading(busy)
            .disabled(selected.is_none())
            .on_click(cx.listener(|this, _, _, cx| this.install_app(cx)));
        if selected.is_none() {
            confirm = confirm.disabled_reason(crate::i18n::tr("apps.selectAppFirst"));
        }
        let footer = div()
            .flex()
            .gap(px(12.0))
            .px(px(20.0))
            .py(px(16.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_base(), 0.5))
            .child(div().flex_1().min_w_0().child(confirm));

        Some(
            Dialog::new("app-install-dialog")
                .max_width(448.0)
                .priority(220)
                .on_dismiss(move |_, cx| {
                    let _ = weak.update(cx, |this, cx| this.close_app_install_dialog(cx));
                })
                .child(div().flex().flex_col().child(header).child(body).child(footer))
                .into_any_element(),
        )
    }
}
