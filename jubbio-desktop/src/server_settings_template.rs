//! TemplateSettings.tsx: editable metadata, nullable patches, structure sync and common save/reset.
use crate::{
    home::HomeView,
    input::{Edited, TextInput},
    rest::types::template::{CreateTemplatePayload, TemplateResponse, UpdateTemplatePayload},
    theme::{alpha, Theme},
    ui::{Button, ButtonVariant, ConfirmDialog, Field},
};
use chrono::{Datelike, NaiveDate};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, SharedString, Window};
use serde_json::Value;
mod calendar;
mod view;
pub struct TemplateState {
    pub loaded: bool,
    pub template: Option<TemplateResponse>,
    pub name: Entity<TextInput>,
    pub description: Entity<TextInput>,
    max_uses: Entity<TextInput>,
    expiry: Option<NaiveDate>,
    calendar: Option<(NaiveDate, gpui::Point<gpui::Pixels>)>,
    pub busy: bool,
    pub confirm_delete: bool,
    error: Option<String>,
    request: u64,
    /// The copy button that was just pressed ("link" / "code"): shows a check mark for two seconds.
    copied: Option<&'static str>,
}
fn expiry_date(template: &TemplateResponse) -> Option<NaiveDate> {
    template
        .expires_at
        .as_deref()
        .and_then(|v| NaiveDate::parse_from_str(v.split('T').next().unwrap_or(v), "%Y-%m-%d").ok())
}
fn iso_date(date: NaiveDate) -> String {
    format!("{}T00:00:00.000Z", date.format("%Y-%m-%d"))
}
fn metadata_patch(
    template: &TemplateResponse,
    name: &str,
    description: &str,
    max_uses: i64,
    expiry: Option<NaiveDate>,
) -> UpdateTemplatePayload {
    UpdateTemplatePayload {
        name: (name.trim() != template.name).then(|| name.trim().to_owned()),
        description: (description != template.description.as_deref().unwrap_or_default()).then(|| {
            if description.trim().is_empty() {
                Value::Null
            } else {
                Value::String(description.trim().into())
            }
        }),
        max_uses: (max_uses != template.max_uses).then_some(max_uses),
        expires_at: (expiry != expiry_date(template))
            .then(|| expiry.map(|d| Value::String(iso_date(d))).unwrap_or(Value::Null)),
    }
}
impl HomeView {
    pub(crate) fn bench_template_fixture(&mut self, cx: &mut Context<Self>) {
        self.ss_template_ensure_loaded(cx);
        let state = self.server_settings.as_mut().unwrap().template.as_mut().unwrap();
        state.request = crate::navigation::next_request_epoch();
        state.error = None;
        state.loaded = true;
        state.template = Some(TemplateResponse {
            code: "qa-template".into(), name: "Test şablonu".into(), max_uses: 20, ..Default::default()
        });
        state.name.update(cx, |input, cx| input.set_text("Test şablonu", cx));
    }

    pub(crate) fn bench_template_overlay(&mut self, dialog: &str, cx: &mut Context<Self>) {
        self.bench_template_fixture(cx);
        let state = self.server_settings.as_mut().unwrap().template.as_mut().unwrap();
        if dialog == "template-delete" {
            state.confirm_delete = true;
        } else {
            state.calendar = Some((chrono::Utc::now().date_naive(), gpui::point(px(520.), px(300.))));
        }
    }

    pub(crate) fn ss_template_ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.server_settings.as_ref().is_none_or(|s| s.template.is_some()) {
            return;
        }
        let name = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("template.settings.namePlaceholder"), false, cx)
                .with_max_len(100)
                .with_max_bytes(400)
        });
        let description = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("template.settings.descriptionPlaceholder"), false, cx)
                .with_max_len(120)
                .with_max_bytes(480)
        });
        let max_uses = cx.new(|cx| {
            let mut input = TextInput::new("0", false, cx).with_max_len(10);
            input.set_text("0", cx);
            input
        });
        for input in [&name, &description, &max_uses] {
            cx.subscribe(input, |_, _, _: &Edited, cx| cx.notify()).detach();
        }
        self.server_settings.as_mut().unwrap().template = Some(TemplateState {
            loaded: false,
            template: None,
            name,
            description,
            max_uses,
            expiry: None,
            calendar: None,
            busy: false,
            confirm_delete: false,
            error: None,
            request: 0,
            copied: None,
        });
        if std::env::var("JUBBIO_BENCH").ok().as_deref() == Some("server-settings")
            && self.server_settings.as_ref().is_some_and(|s| s.guild_id == "qa-guild")
        {
            let fixture = serde_json::from_value(serde_json::json!({"code":"qa-template","name":"Jubbio Topluluğu","description":"Tasarım ve paylaşım için başlangıç sunucusu.","max_uses":0,"usage_count":12,"created_at":"2026-11-20T10:00:00Z","updated_at":"2026-11-25T10:00:00Z"})).unwrap();
            let t = self.server_settings.as_mut().unwrap().template.as_mut().unwrap();
            t.loaded = true;
            t.template = Some(fixture);
            self.ss_template_reset(cx);
            return;
        }
        self.ss_template_load(cx);
    }
    fn ss_template_load(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let Some(ts) = state.template.as_mut() else { return };
        ts.loaded = false;
        ts.error = None;
        ts.request = crate::navigation::next_request_epoch();
        let request = ts.request;
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::templates::get_guild_template(&api, &target),
            move |this, result, cx| {
                let Some(ts) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.template.as_mut())
                    .filter(|t| t.request == request)
                else {
                    return;
                };
                ts.loaded = true;
                match result {
                    Ok(template) => {
                        ts.template = Some(template);
                        this.ss_template_reset(cx);
                    }
                    Err(error) if error.status == Some(404) => {
                        ts.template = None;
                    }
                    Err(error) => ts.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
    }
    pub(crate) fn ss_template_dirty(&self, cx: &Context<Self>) -> bool {
        let Some(ts) = self
            .server_settings
            .as_ref()
            .and_then(|s| s.template.as_ref())
            .filter(|t| t.loaded)
        else {
            return false;
        };
        let name = ts.name.read(cx).text();
        let Some(template) = &ts.template else {
            return !name.trim().is_empty();
        };
        name != template.name
            || ts.description.read(cx).text() != template.description.as_deref().unwrap_or_default()
            || ts.max_uses.read(cx).text().parse::<i64>().unwrap_or(0).max(0) != template.max_uses
            || ts.expiry != expiry_date(template)
    }
    pub(crate) fn ss_template_saving(&self) -> bool {
        self.server_settings
            .as_ref()
            .and_then(|s| s.template.as_ref())
            .is_some_and(|t| t.busy)
    }
    pub(crate) fn ss_template_reset(&mut self, cx: &mut Context<Self>) {
        let Some(ts) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.template.as_mut())
            .filter(|t| !t.busy)
        else {
            return;
        };
        let (name, description, max_uses, expiry) = ts
            .template
            .as_ref()
            .map(|t| {
                (
                    t.name.clone(),
                    t.description.clone().unwrap_or_default(),
                    t.max_uses,
                    expiry_date(t),
                )
            })
            .unwrap_or_default();
        ts.name.update(cx, |i, cx| i.set_text(&name, cx));
        ts.description.update(cx, |i, cx| i.set_text(&description, cx));
        ts.max_uses.update(cx, |i, cx| i.set_text(&max_uses.to_string(), cx));
        ts.expiry = expiry;
        ts.calendar = None;
        cx.notify();
    }
    pub(crate) fn ss_template_save(&mut self, cx: &mut Context<Self>) {
        self.ss_template_commit(false, cx);
    }
    fn ss_template_commit(&mut self, structure_only: bool, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let access = self.resolved_guild_access(&guild);
        if !(access.owner || access.owner_bypass) {
            return;
        }
        let Some(ts) = state.template.as_ref().filter(|t| t.loaded && !t.busy) else {
            return;
        };
        let name = ts.name.read(cx).text().trim().to_owned();
        if !structure_only && name.is_empty() {
            self.toast(
                crate::auth::ToastKind::Error,
                crate::i18n::tr("template.settings.nameRequired"),
                "",
                cx,
            );
            return;
        }
        let description = ts.description.read(cx).text().to_owned();
        let max_uses = ts.max_uses.read(cx).text().parse::<i64>().unwrap_or(0).max(0);
        let expiry = ts.expiry;
        let existing = ts.template.clone();
        let old = existing.clone();
        let patch = existing
            .as_ref()
            .map(|t| metadata_patch(t, &name, &description, max_uses, expiry));
        self.server_settings.as_mut().unwrap().template.as_mut().unwrap().busy = true;
        let target = guild.clone();
        self.run_in_background(
            move |api| {
                if existing.is_some() {
                    crate::rest::templates::sync_guild_template(
                        &api,
                        &target,
                        if structure_only { None } else { patch.as_ref() },
                    )
                } else {
                    crate::rest::templates::create_guild_template(
                        &api,
                        &target,
                        &CreateTemplatePayload {
                            name,
                            description: (!description.trim().is_empty()).then(|| description.trim().into()),
                            max_uses: (max_uses > 0).then_some(max_uses),
                            expires_at: expiry.map(iso_date),
                        },
                    )
                }
            },
            move |this, result, cx| {
                let Some(ts) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.template.as_mut())
                else {
                    return;
                };
                ts.busy = false;
                match result {
                    Ok(response) => {
                        let serialized = ts
                            .template
                            .as_ref()
                            .map(|t| t.serialized_guild.clone())
                            .unwrap_or_default();
                        let mut value = serde_json::to_value(response.template).unwrap_or_default();
                        value["serialized_guild"] = serde_json::to_value(serialized).unwrap_or_default();
                        match serde_json::from_value(value) {
                            Ok(template) => {
                                ts.template = Some(template);
                                if !structure_only {
                                    this.ss_template_reset(cx);
                                }
                                this.toast(
                                    crate::auth::ToastKind::Success,
                                    crate::i18n::tr(if old.is_some() {
                                        "template.settings.syncSuccess"
                                    } else {
                                        "template.settings.createSuccess"
                                    }),
                                    "",
                                    cx,
                                );
                            }
                            Err(error) => this.toast(crate::auth::ToastKind::Error, &error.to_string(), "", cx),
                        }
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
    fn ss_template_delete(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        let access = self.resolved_guild_access(&guild);
        if !(access.owner || access.owner_bypass) {
            return;
        }
        let Some(ts) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.template.as_mut())
            .filter(|t| !t.busy && t.confirm_delete && t.template.is_some())
        else {
            return;
        };
        ts.busy = true;
        let target = guild.clone();
        self.run_in_background(
            move |api| crate::rest::templates::delete_guild_template(&api, &target),
            move |this, result, cx| {
                let Some(ts) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.template.as_mut())
                else {
                    return;
                };
                ts.busy = false;
                match result {
                    Ok(_) => {
                        ts.confirm_delete = false;
                        ts.template = None;
                        this.ss_template_reset(cx);
                        this.toast(
                            crate::auth::ToastKind::Success,
                            crate::i18n::tr("template.settings.deleteSuccess"),
                            "",
                            cx,
                        );
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
    pub(crate) fn ss_template_close_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(ts) = self
            .server_settings
            .as_mut()
            .filter(|s| s.active == "template")
            .and_then(|s| s.template.as_mut())
        else {
            return false;
        };
        if ts.calendar.take().is_some() {
            cx.notify();
            return true;
        }
        if ts.confirm_delete {
            if !ts.busy {
                ts.confirm_delete = false;
                cx.notify();
            }
            return true;
        }
        false
    }
    pub(crate) fn ss_template_confirm(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ts = self.server_settings.as_ref()?.template.as_ref()?;
        if !ts.confirm_delete {
            return None;
        }
        let close = cx.entity();
        Some(
            ConfirmDialog::new(
                "ss-template-delete-confirm",
                crate::i18n::tr("template.settings.deleteConfirmTitle"),
            )
            .icon("icons/solar-trash-bin-trash-bold-duotone.svg")
            .description(crate::i18n::tr("template.settings.deleteConfirmDesc"))
            .danger()
            .loading(ts.busy)
            .cancel_disabled(ts.busy)
            .confirm_label(crate::i18n::tr("template.settings.deleteConfirmButton"))
            .on_dismiss(move |_, cx| {
                close.update(cx, |this, cx| {
                    this.ss_template_close_overlay(cx);
                })
            })
            .on_cancel(cx.listener(|this, _, _, cx| {
                this.ss_template_close_overlay(cx);
            }))
            .on_confirm(cx.listener(|this, _, _, cx| this.ss_template_delete(cx)))
            .into_any_element(),
        )
    }
}
