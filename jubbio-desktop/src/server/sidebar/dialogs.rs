use super::*;
use crate::app_api::{AppInstallation, CreateChannelBody};
use crate::input::TextInput;
use crate::rest::channels::{self, CloneChannelPayload, CreateCategoryPayload};
mod form;

use crate::ui::dialog::{
    dialog_body, dialog_description, dialog_footer, dialog_header, dialog_title, Dialog, DialogButton,
};

#[derive(Clone)]
pub(super) enum Operation {
    CreateChannel(Option<String>),
    CreateCategory,
    CloneChannel { id: String, name: String, kind: String },
    DeleteChannel { id: String, name: String },
    DeleteCategory { id: String, name: String },
}

impl Operation {
    fn title(&self) -> &'static str {
        tr(match self {
            Self::CreateChannel(_) => "server.createChannel.title",
            Self::CreateCategory => "server.createCategory.title",
            Self::CloneChannel { .. } => "server.duplicateChannel.title",
            Self::DeleteChannel { .. } => "server.deleteChannelTitle",
            Self::DeleteCategory { .. } => "server.deleteCategoryTitle",
        })
    }

    fn allowed(&self, access: crate::permissions::GuildAccess) -> bool {
        access.has(MANAGE_CHANNELS) || matches!(self, Self::CreateCategory) && access.has(MANAGE_GUILD)
    }
}

pub(crate) struct SidebarDialog {
    operation: Operation,
    input: Entity<TextInput>,
    url: Option<Entity<TextInput>>,
    channel_type: &'static str,
    private: bool,
    busy: bool,
    installations: Option<Fetch<Vec<AppInstallation>>>,
    installation: Option<(String, String)>,
    install: Option<form::InstallDialog>,
}

impl HomeView {
    fn channel_dialog_guild(&self) -> Option<String> {
        self.server_settings.as_ref().map(|s| s.guild_id.clone()).or_else(|| self.channel_sidebar_guild())
    }
    fn channel_dialog_slot(&mut self) -> Option<&mut Option<SidebarDialog>> {
        if let Some(settings) = self.server_settings.as_mut() { return Some(&mut settings.create_channel); }
        Some(&mut self.server.as_mut()?.channel_sidebar_dialog)
    }
    fn channel_dialog_ref(&self) -> Option<&SidebarDialog> {
        if let Some(settings) = self.server_settings.as_ref() { return settings.create_channel.as_ref(); }
        self.server.as_ref()?.channel_sidebar_dialog.as_ref()
    }
    fn channel_dialog_mut(&mut self) -> Option<&mut SidebarDialog> { self.channel_dialog_slot()?.as_mut() }
    pub(crate) fn ss_open_rules_channel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_sidebar_dialog(Operation::CreateChannel(None), cx);
        self.select_sidebar_channel_type("rules", cx);
        if let Some(dialog) = self.channel_dialog_ref() { dialog.input.read(cx).focus(window); }
    }
    pub(crate) fn ss_close_create_channel(&mut self, cx: &mut Context<Self>) { self.dismiss_sidebar_dialog(cx); }

    pub(super) fn set_sidebar_dialog(&mut self, operation: Operation, cx: &mut Context<Self>) {
        let Some(guild) = self.channel_dialog_guild() else {
            return;
        };
        if !operation.allowed(self.resolved_guild_access(&guild)) {
            return;
        }
        let placeholder = tr(match &operation {
            Operation::CreateCategory => "server.createCategory.placeholder",
            Operation::CloneChannel { .. } => "server.duplicateChannel.copyChannelName",
            _ => "server.createChannel.placeholders.text",
        });
        let input = cx.new(|cx| TextInput::new(placeholder, false, cx).with_max_len(50));
        cx.subscribe(&input, |_, _, _: &crate::input::Edited, cx| cx.notify())
            .detach();
        if !matches!(operation, Operation::CloneChannel { .. }) {
            cx.subscribe(&input, |this, _, _: &crate::input::Submit, cx| {
                if this.sidebar_form_valid(cx) {
                    this.submit_sidebar_dialog(cx);
                }
            })
            .detach();
        }
        if let Operation::CloneChannel { name, .. } = &operation {
            let suggestion = format!("{name}-{}", tr("server.duplicateChannel.copySuffix"));
            input.update(cx, |input, cx| {
                input.set_placeholder(suggestion.clone(), cx);
                input.set_text(&suggestion, cx);
            });
        }
        let url = matches!(operation, Operation::CreateChannel(_)).then(|| {
            let url = crate::url_channel::input(cx);
            cx.subscribe(&url, |this, _, _: &crate::input::Submit, cx| {
                if this.sidebar_form_valid(cx) {
                    this.submit_sidebar_dialog(cx);
                }
            }).detach();
            url
        });
        let Some(slot) = self.channel_dialog_slot() else {
            return;
        };
        *slot = Some(SidebarDialog {
            operation,
            input,
            url,
            channel_type: "text",
            private: false,
            busy: false,
            installations: None,
            installation: None,
            install: None,
        });
        cx.notify();
    }

    pub(super) fn open_sidebar_dialog(&mut self, operation: Operation, window: &mut Window, cx: &mut Context<Self>) {
        self.set_sidebar_dialog(operation, cx);
        if let Some(dialog) = self.channel_dialog_ref()
        {
            dialog.input.read(cx).focus(window);
        }
    }

    fn dismiss_sidebar_dialog(&mut self, cx: &mut Context<Self>) {
        if let Some(slot) = self.channel_dialog_slot() {
            if slot.as_ref().is_some_and(|dialog| !dialog.busy) {
                *slot = None;
                cx.notify();
            }
        }
    }

    pub(crate) fn channel_sidebar_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.channel_dialog_ref()?;
        if !matches!(dialog.operation, Operation::DeleteChannel { .. } | Operation::DeleteCategory { .. }) {
            return self.sidebar_form_dialog(cx);
        }
        let busy = dialog.busy;
        let operation = dialog.operation.clone();
        let weak = cx.entity().downgrade();
        let mut body = dialog_body();
        let (name, channel) = match &operation {
            Operation::DeleteChannel { name, .. } => (name.clone(), true),
            Operation::DeleteCategory { name, .. } => (name.clone(), false),
            _ => return None,
        };
        let (about, warning, label) = if channel {
            ("server.deleteChannelAbout", "server.deleteChannelWarning", "server.deleteChannelTitle")
        } else {
            ("server.deleteCategoryAbout", "server.deleteCategoryWarning", "server.deleteCategoryTitle")
        };
        let mut box_body = div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .p(px(12.0))
            .rounded(px(10.0))
            .bg(alpha(Theme::danger(), 0.06))
            .border_1()
            .border_color(alpha(Theme::danger(), 0.2))
            .child(
                div()
                    .text_sm()
                    .text_color(Theme::danger())
                    .child(crate::i18n::lookup(&format!("{warning}Title")).unwrap_or_default()),
            );
        for index in 1..=3 {
            box_body = box_body.child(
                div()
                    .text_sm()
                    .text_color(Theme::text_secondary())
                    .child(crate::i18n::lookup(&format!("{warning}{index}")).unwrap_or_default()),
            );
        }
        body = body.child(box_body);
        let description = format!("{name} {}", tr(about));
        let cancel = DialogButton::new("channel-sidebar-cancel", tr("common.cancel"))
            .disabled(busy)
            .on_click(cx.listener(|this, _, _, cx| this.dismiss_sidebar_dialog(cx)));
        let confirm = crate::ui::Btn::new("channel-sidebar-confirm", tr(label))
            .kind(crate::ui::BtnKind::Danger)
            .loading(busy)
            .on_click(cx.listener(|this, _, _, cx| this.submit_sidebar_dialog(cx)));
        Some(
            Dialog::new("channel-sidebar-dialog")
                .max_width(448.0)
                .on_dismiss(move |_, cx| {
                    let _ = weak.update(cx, |this, cx| this.dismiss_sidebar_dialog(cx));
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            dialog_header()
                                .gap(px(6.0))
                                .child(dialog_title(operation.title(), 18.0))
                                .child(dialog_description(description, 14.0)),
                        )
                        .child(body)
                        .child(
                            dialog_footer()
                                .child(cancel)
                                .child(div().flex_1().min_w_0().child(confirm)),
                        ),
                )
                .into_any_element(),
        )
    }

    fn select_sidebar_channel_type(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        let Some(guild) = self.channel_dialog_guild() else {
            return;
        };
        let Some(dialog) = self.channel_dialog_mut()
            .filter(|dialog| !dialog.busy)
        else {
            return;
        };
        dialog.channel_type = kind;
        let placeholder = crate::i18n::lookup(&format!("server.createChannel.placeholders.{kind}"))
            .unwrap_or_else(|| tr("server.createChannel.placeholders.default"));
        dialog
            .input
            .update(cx, |input, cx| input.set_placeholder(placeholder, cx));
        cx.notify();
        if kind != "app" {
            return;
        }
        // React reloads the installations (and clears the choice) every time the app type is picked.
        let key = dialog.input.entity_id();
        dialog.installation = None;
        dialog.installations = Some(Fetch::Loading);
        self.run_in_background(
            move |api| api.app_installations(&guild),
            move |this, result, cx| {
                let Some(dialog) = this.channel_dialog_mut()
                    .filter(|dialog| dialog.input.entity_id() == key && dialog.channel_type == "app")
                else {
                    return;
                };
                dialog.installations = Some(match result {
                    Ok(mut items) => {
                        let mut slugs = HashSet::new();
                        items.retain(|app| app.builtin_slug.as_ref().is_none_or(|slug| slugs.insert(slug.clone())));
                        Fetch::Ready(items)
                    }
                    Err(error) => Fetch::Failed(error.message),
                });
                cx.notify();
            },
            cx,
        );
    }

    fn submit_sidebar_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(guild) = self.channel_dialog_guild() else {
            return;
        };
        let access = self.resolved_guild_access(&guild);
        let Some(dialog) = self.channel_dialog_ref()
        else {
            return;
        };
        if dialog.busy || !dialog.operation.allowed(access) {
            return;
        }
        let operation = dialog.operation.clone();
        let name = dialog.input.read(cx).text().trim().to_owned();
        let channel_type = dialog.channel_type.to_owned();
        let url = if channel_type == "url" {
            let Some(url) = dialog.url.as_ref().and_then(|input| crate::url_channel::parse(input.read(cx).text())) else {
                return;
            };
            Some(url.to_string())
        } else {
            None
        };
        let installation = if channel_type == "app" {
            let Some(installation) = dialog.installation.clone() else {
                return;
            };
            Some(installation)
        } else {
            None
        };
        let url_action = url.is_some();
        let private = dialog.private;
        let dialog_id = dialog.input.entity_id();
        if installation.is_some() && !self.guard_moderation(crate::moderation_ui::Action::AppManage, Some(&guild), cx) { return; }
        if !matches!(
            operation,
            Operation::DeleteChannel { .. } | Operation::DeleteCategory { .. }
        ) && crate::rules::validate_general_name(
            &name,
            if matches!(operation, Operation::CreateCategory) { crate::i18n::tr("server.createCategory.categoryName") } else { crate::i18n::tr("server.createChannel.channelName") },
        )
        .is_some()
        {
            return;
        }
        if let Some(dialog) = self.channel_dialog_mut() {
            dialog.busy = true;
        }
        cx.notify();
        let request_guild = guild.clone();
        self.run_in_background(
            move |api| {
                let guild = &request_guild;
                match operation {
                    Operation::CreateChannel(category_id) => api
                        .create_channel(
                            guild,
                            &CreateChannelBody {
                                name,
                                user_limit: (channel_type == "voice").then_some(4),
                                channel_type,
                                url,
                                is_private: private,
                                category_id,
                                app_installation_id: installation.as_ref().map(|(id, _)| id.clone()),
                                app_version: installation.map(|(_, version)| version),
                                ..Default::default()
                            },
                        )
                        .map(|channel| (!url_action && channel.channel_type != "url").then_some(channel.id)),
                    Operation::CreateCategory => {
                        channels::create_category(&api, guild, &CreateCategoryPayload { name }).map(|_| None)
                    }
                    Operation::CloneChannel { id, .. } => {
                        channels::clone_channel(&api, guild, &id, Some(&CloneChannelPayload { name: Some(name) }))
                            .map(|_| None)
                    }
                    Operation::DeleteChannel { id, .. } => channels::delete_channel(&api, guild, &id).map(|_| None),
                    Operation::DeleteCategory { id, .. } => channels::delete_category(&api, guild, &id).map(|_| None),
                }
            },
            move |this, result, cx| {
                if this.channel_dialog_guild().as_deref() != Some(guild.as_str()) {
                    return;
                }
                let from_settings = this.server_settings.is_some();
                let Some(dialog) = this.channel_dialog_mut()
                    .filter(|dialog| dialog.input.entity_id() == dialog_id)
                else {
                    return;
                };
                match result {
                    Ok(new_channel) => {
                        if let Some(slot) = this.channel_dialog_slot() { *slot = None; }
                        if !from_settings {
                            if let Some(channel) = new_channel {
                                this.open_channel_by_user(channel, cx);
                            }
                        }
                    }
                    Err(_) => dialog.busy = false,
                }
                cx.notify();
            },
            cx,
        );
    }
}

#[cfg(test)]
#[gpui::test]
fn stage_and_announcement_form_and_channel_icons(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    let (home, cx) = cx.add_window_view(|_, cx| {
        let mut home = HomeView::create(cx, false);
        home.bench_start("chat-search".into(), cx);
        home.bench = None;
        home.message_search.search_open = false;
        home.set_sidebar_dialog(Operation::CreateChannel(None), cx);
        home
    });
    cx.simulate_resize(gpui::size(px(1280.), px(800.)));
    for (kind, selector, path) in [
        ("announcement", "create-channel-type-announcement", "icons/solar-megaphone-bold-duotone.svg"),
        ("stage", "create-channel-type-stage", "icons/solar-microphone-bold-duotone.svg"),
        ("url", "create-channel-type-url", "icons/solar-square-arrow-right-up-bold-duotone.svg"),
    ] {
        cx.run_until_parked();
        cx.update(|window, cx| { window.refresh(); window.draw(cx).clear() });
        let bounds = cx.debug_bounds(selector).expect("channel option");
        cx.simulate_click(bounds.center(), gpui::Modifiers::none());
        home.update(cx, |home, _| assert_eq!(home.channel_dialog_ref().unwrap().channel_type, kind));
        assert_eq!(crate::server::channel_type_icon(kind), path);
        assert!(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join(path).is_file());
    }
}

#[cfg(test)]
#[gpui::test]
fn url_channel_form_switches_the_address_field(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        jubbio_ui::init(cx);
        crate::input::bind_keys(cx);
    });
    let (_, cx) = cx.add_window_view(|_, cx| {
        let mut home = HomeView::create(cx, false);
        home.bench_start("chat-search".into(), cx);
        home.bench = None;
        home.message_search.search_open = false;
        home.set_sidebar_dialog(Operation::CreateChannel(None), cx);
        home
    });
    cx.simulate_resize(gpui::size(px(1280.), px(800.)));
    let draw = |cx: &mut gpui::VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear()
        });
    };
    draw(cx);
    assert!(cx.debug_bounds("channel-url-field").is_none());
    for (selector, visible) in [("create-channel-type-url", true), ("create-channel-type-text", false)] {
        let bounds = cx.debug_bounds(selector).expect(selector);
        cx.simulate_click(bounds.center(), gpui::Modifiers::none());
        draw(cx);
        assert_eq!(cx.debug_bounds("channel-url-field").is_some(), visible);
    }
}

#[cfg(test)]
#[gpui::test]
fn url_channel_creation_clone_and_delete_do_not_open_chat(cx: &mut gpui::TestAppContext) {
    use serde_json::json;
    cx.update(jubbio_ui::init);
    let (session, requests) = crate::app_api::fixture_session(vec![
        json!({"id":"20","type":"url","name":"docs"}),
        json!({"id":"21","type":"url","name":"copy"}),
        json!({"message":"deleted"}),
    ]);
    let home = cx.new(|cx| {
        let mut home = HomeView::create(cx, false);
        home.bench_start("chat-search".into(), cx);
        home.data_mut().unwrap().session = session;
        home
    });
    let original = home.update(cx, |home, cx| {
        let original = home.open_scope();
        home.set_sidebar_dialog(Operation::CreateChannel(Some("42".into())), cx);
        home.select_sidebar_channel_type("url", cx);
        let dialog = home.channel_dialog_mut().unwrap();
        dialog.private = true;
        dialog.input.update(cx, |input, cx| input.set_text("docs", cx));
        let url = dialog.url.clone().unwrap();
        url.update(cx, |input, cx| input.set_text("javascript:alert(1)", cx));
        assert!(!home.sidebar_form_valid(cx));
        home.submit_sidebar_dialog(cx);
        assert!(!home.channel_dialog_ref().unwrap().busy);
        url.update(cx, |input, cx| input.set_text("https://example.org/docs", cx));
        assert!(home.sidebar_form_valid(cx));
        home.submit_sidebar_dialog(cx);
        original
    });
    cx.run_until_parked();
    for action in ["clone-channel", "delete-channel"] {
        home.update(cx, |home, cx| {
            assert!(home.channel_dialog_ref().is_none());
            assert_eq!(home.open_scope(), original);
            // The order of React `ChannelButton`; empty names are separators.
            let text = home.channel_sidebar_menu_entries("20", "text");
            let order: Vec<_> = text.iter().map(|e| if e.separator { "" } else { e.action.as_ref() })
                .filter(|action| *action != "copy-id").collect();
            let start = ["mark-read", "", "notification-settings", "mute", "", "channel-settings", "clone-channel", "",
                "copy-channel-link", "personal-pin"];
            assert_eq!(order[..start.len()], start);
            assert_eq!(order.last(), Some(&"delete-channel"));
            let entries = home.channel_sidebar_menu_entries("20", "url");
            assert!(entries.iter().any(|e| e.action.as_ref() == action));
            assert!(entries.iter().all(|e| e.separator || matches!(e.action.as_ref(),
                "channel-settings" | "clone-channel" | "delete-channel" | "copy-id")));
            home.channel_menu_picked("20".into(), "docs".into(), "url".into(), action, cx);
            home.submit_sidebar_dialog(cx);
        });
        cx.run_until_parked();
    }
    home.update(cx, |home, _| {
        assert!(home.channel_dialog_ref().is_none());
        assert_eq!(home.open_scope(), original);
    });
    let calls = requests();
    assert_eq!(calls.iter().map(|line| line.trim_end()).collect::<Vec<_>>(), [
        "POST /api/v1/guilds/qa-guild/channels HTTP/1.1",
        "POST /api/v1/guilds/qa-guild/channels/20/clone HTTP/1.1",
        "DELETE /api/v1/channels/qa-guild/20 HTTP/1.1",
    ]);
}
