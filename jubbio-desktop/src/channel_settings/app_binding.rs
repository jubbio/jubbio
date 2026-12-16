//! Read-only release info. The server resolves legacy installation IDs.
use super::*;
use crate::ui::dialog::{dialog_description, dialog_title, Dialog};
use gpui::SharedString;

#[derive(Default)]
pub(crate) struct AppBinding {
    guild: String,
    channel: String,
    busy: bool,
    version: String,
    error: String,
}

fn load_error() -> &'static str {
    crate::i18n::tr("appBinding.loadFailed")
}

impl HomeView {
    pub(crate) fn bench_app_version(&mut self) {
        self.app_binding = Some(AppBinding {
            guild: "qa-guild".into(),
            channel: "qa-chat".into(),
            version: "1.0.3".into(),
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

    /// `show()`: opens the dialog and loads the current version of the channel's application.
    pub(crate) fn cs_app_binding_show(&mut self, guild: String, channel: String, cx: &mut Context<Self>) {
        self.app_binding = Some(AppBinding {
            guild: guild.clone(),
            channel: channel.clone(),
            busy: true,
            ..Default::default()
        });
        cx.notify();
        let (guild_id, channel_id) = (guild.clone(), channel.clone());
        self.run_in_background(
            move |api| {
                let details = crate::rest::channels::get_channel_details(&api, &guild, &channel)?;
                let Some(id) = details.app_installation_id else {
                    return Ok(None);
                };
                let info =
                    crate::rest::components::app::apps::app_binding_settings::get_installation(&api, &guild, &id)?;
                Ok(Some(info.data.version))
            },
            move |this, result, cx| {
                let Some(binding) = this
                    .app_binding
                    .as_mut()
                    .filter(|b| b.guild == guild_id && b.channel == channel_id)
                else {
                    return;
                };
                binding.busy = false;
                match result {
                    Ok(Some(version)) => binding.version = version,
                    _ => binding.error = load_error().to_owned(),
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

    pub(crate) fn cs_app_binding_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let binding = self.app_binding.as_ref()?;
        let weak = cx.entity().downgrade();
        let description = crate::i18n::tr("appBinding.autoUpdate");
        let mut body = div().flex().flex_col().gap(px(16.0)).p(px(24.0)).child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(dialog_title(crate::i18n::tr("appBinding.channelVersion"), 18.0))
                .child(dialog_description(description, 14.0)),
        );
        if !binding.version.is_empty() {
            body = body.child(
                div()
                    .text_size(px(14.0))
                    .text_color(Theme::text_primary())
                    .child(SharedString::from(crate::i18n::format(
                        "appBinding.currentVersion",
                        &[("version", &binding.version)],
                    ))),
            );
        }
        if !binding.error.is_empty() {
            body = body.child(
                div()
                    .text_size(px(14.0))
                    .text_color(Theme::text_primary())
                    .child(SharedString::from(binding.error.clone())),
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
