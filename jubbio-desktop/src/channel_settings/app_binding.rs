//! `AppBindingSettings.tsx`: the "Uygulama sürümü" dialog of an app channel. It lists the installed versions of the
//! channel's application and moves the channel to the chosen one; a Jubbio-provided game follows the current release
//! on its own and only shows the version.
use super::*;
use crate::ui::dialog::{dialog_description, dialog_title, Dialog};
use gpui::{FontWeight, SharedString};
use jubbio_ui::Select;

#[derive(Clone)]
pub(crate) struct BindingRow {
    id: String,
    version: String,
    provider: Option<String>,
}

/// The open dialog (React `open`, `rows`, `selected`, `busy`, `error`).
#[derive(Default)]
pub(crate) struct AppBinding {
    guild: String,
    channel: String,
    busy: bool,
    rows: Vec<BindingRow>,
    selected: String,
    error: String,
}

fn load_error() -> &'static str {
    crate::i18n::tr("appBinding.loadFailed")
}

fn save_error() -> &'static str {
    crate::i18n::tr("appBinding.saveFailed")
}

impl HomeView {
    pub(crate) fn bench_app_version(&mut self) {
        self.app_binding = Some(AppBinding {
            guild: "qa-guild".into(), channel: "qa-chat".into(), selected: "fixture-2".into(),
            rows: (0..4).map(|patch| BindingRow {
                id: format!("fixture-{patch}"), version: format!("1.0.{patch}"), provider: None,
            }).collect(),
            ..Default::default()
        });
    }

    /// The plain "Uygulama sürümü" button above the general settings of an app channel.
    pub(super) fn cs_app_binding_trigger(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("cs-app-binding-open")
            .px(px(12.0))
            .py(px(4.0))
            .cursor_pointer()
            .text_size(px(14.0))
            .text_color(Theme::text_secondary())
            .child(SharedString::from(crate::i18n::tr("appChannel.version")))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(state) = this.channel_settings.as_ref() {
                    let (guild, channel) = (state.guild_id.clone(), state.channel_id.clone());
                    this.cs_app_binding_show(guild, channel, cx);
                }
            }))
            .into_any_element()
    }

    /// `show()`: opens the dialog and loads the versions of the channel's application.
    pub(crate) fn cs_app_binding_show(&mut self, guild: String, channel: String, cx: &mut Context<Self>) {
        self.app_binding = Some(AppBinding { guild: guild.clone(), channel: channel.clone(), busy: true, ..Default::default() });
        cx.notify();
        let (guild_id, channel_id) = (guild.clone(), channel.clone());
        self.run_in_background(
            move |api| {
                let details = crate::rest::channels::get_channel_details(&api, &guild, &channel)?;
                let rows = crate::rest::apps::installations(&api, &guild)?.data;
                Ok((details.app_installation_id, rows))
            },
            move |this, result, cx| {
                let Some(binding) = this.app_binding.as_mut().filter(|b| b.guild == guild_id && b.channel == channel_id) else {
                    return;
                };
                binding.busy = false;
                let loaded = result.ok().and_then(|(current, rows)| {
                    let current = current?;
                    let application = rows.iter().find(|row| row.id == current)?.application_id.clone();
                    let rows = rows
                        .into_iter()
                        .filter(|row| row.application_id == application)
                        .map(|row| BindingRow { id: row.id, version: row.version, provider: row.provider })
                        .collect::<Vec<_>>();
                    Some((current, rows))
                });
                match loaded {
                    Some((current, rows)) => {
                        binding.selected = current;
                        binding.rows = rows;
                    }
                    None => binding.error = load_error().to_owned(),
                }
                cx.notify();
            },
            cx,
        );
    }

    /// `save()`: moves the channel to the selected installation.
    fn cs_app_binding_save(&mut self, cx: &mut Context<Self>) {
        let scope = self.app_binding.as_ref().map(|binding| binding.guild.clone());
        if !self.guard_moderation(crate::moderation_ui::Action::AppManage, scope.as_deref(), cx) { return; }
        let Some(binding) = self.app_binding.as_mut() else { return };
        let (guild, channel) = (binding.guild.clone(), binding.channel.clone());
        let Some(row) = binding.rows.iter().find(|row| row.id == binding.selected).cloned() else { return };
        binding.busy = true;
        binding.error.clear();
        cx.notify();
        let (guild_id, channel_id) = (guild.clone(), channel.clone());
        self.run_in_background(
            move |api| {
                crate::rest::channels::update_channel(
                    &api,
                    &guild,
                    &channel,
                    &crate::rest::channels::ChannelSettingsPayload {
                        app_installation_id: Some(row.id),
                        app_version: Some(row.version),
                        ..Default::default()
                    },
                )
            },
            move |this, result, cx| {
                if !this.app_binding.as_ref().is_some_and(|b| b.guild == guild_id && b.channel == channel_id) {
                    return;
                }
                match result {
                    Ok(_) => {
                        this.app_binding = None;
                        // `onChanged`: an open app channel reloads its launch for the new release.
                        this.app_channel_reload(&guild_id, &channel_id, cx);
                    }
                    Err(_) => {
                        if let Some(binding) = this.app_binding.as_mut() {
                            binding.busy = false;
                            binding.error = save_error().to_owned();
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn cs_app_binding_close(&mut self, cx: &mut Context<Self>) {
        if self.app_binding.as_ref().is_some_and(|b| !b.busy) {
            self.app_binding = None;
            cx.notify();
        }
    }

    /// The dialog: `DialogTitle`, `DialogDescription`, the version, the error and the save button.
    pub(crate) fn cs_app_binding_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let binding = self.app_binding.as_ref()?;
        let provided = binding.rows.iter().find(|row| row.provider.as_deref() == Some("jubbio")).cloned();
        let busy = binding.busy;
        let selected = binding.selected.clone();
        let error = binding.error.clone();
        let can_save = !busy && binding.rows.iter().any(|row| row.id == selected);
        let rows = binding.rows.clone();
        let weak = cx.entity().downgrade();

        let description = if provided.is_some() {
            crate::i18n::tr("appBinding.autoUpdate")
        } else {
            crate::i18n::tr("appBinding.switchHint")
        };
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(24.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(dialog_title(crate::i18n::tr("appBinding.channelVersion"), 18.0))
                    .child(dialog_description(description, 14.0)),
            );
        if let Some(provided) = &provided {
            body = body.child(
                div().text_size(px(14.0)).text_color(Theme::text_primary()).child(SharedString::from(crate::i18n::format("appBinding.currentVersion", &[("version", &provided.version)]))),
            );
        } else {
            let mut select = Select::new("cs-app-binding-version", Some(SharedString::from(selected)))
                .full_width()
                .disabled(busy);
            for row in &rows {
                select = select.option(row.id.clone(), row.version.clone());
            }
            body = body.child(select.on_change(cx.listener(|this, value: &SharedString, _, cx| {
                if let Some(binding) = this.app_binding.as_mut() {
                    binding.selected = value.to_string();
                    cx.notify();
                }
            })));
        }
        if !error.is_empty() {
            body = body.child(div().text_size(px(14.0)).text_color(Theme::text_primary()).child(SharedString::from(error)));
        }
        if provided.is_none() {
            body = body.child(
                div().flex().child(
                    div()
                        .id("cs-app-binding-save")
                        .px(px(16.0))
                        .py(px(8.0))
                        .rounded(px(4.0))
                        .bg(Theme::accent_primary())
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::NORMAL))
                        .text_color(Theme::on_accent_button())
                        .when(!can_save, |d| d.opacity(0.5))
                        .when(can_save, |d| {
                            d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.cs_app_binding_save(cx)))
                        })
                        .child(SharedString::from(crate::i18n::tr("appBinding.useVersion"))),
                ),
            );
        }
        Some(
            Dialog::new("cs-app-binding-dialog")
                .plain()
                .max_width(512.0)
                .on_dismiss(move |_, cx| {
                    let _ = weak.update(cx, |this, cx| this.cs_app_binding_close(cx));
                })
                .child(body)
                .into_any_element(),
        )
    }
}
