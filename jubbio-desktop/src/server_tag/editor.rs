use super::{
    api::{self, Settings, Style},
    cache,
};
use crate::{
    auth::ToastKind,
    home::HomeView,
    i18n::{format, tr},
    input::{Edited, TextInput},
};
use gpui::{div, prelude::*, AnyElement, Context, Entity};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Save,
    Disable,
}

#[derive(Default)]
pub(crate) struct Editor {
    request: u64,
    failed: bool,
    pub(super) saved: Option<Settings>,
    pub(super) text: Option<Entity<TextInput>>,
    pub(super) hex: Option<Entity<TextInput>>,
    pub(super) draft: Style,
    pub(super) motion: Option<super::preview::Motion>,
    pub(super) hue: f32,
    pub(super) confirm: Option<Action>,
    pub(super) saving: bool,
}

impl Editor {
    pub(super) fn display(&mut self, data: Settings, cx: &mut Context<HomeView>) {
        // Balance and tier updates do not replace the design being edited.
        if self
            .saved
            .as_ref()
            .is_none_or(|previous| previous.revision != data.revision)
        {
            self.draft = data.draft();
            let input = cx.new(|cx| {
                let mut input = TextInput::new("JUB", false, cx).with_max_len(4).with_text_size(16.);
                input.set_text(&self.draft.tag, cx);
                input
            });
            cx.subscribe(&input, |this, entity, _: &Edited, cx| {
                if let Some(e) = this.editable_tag().filter(|e| e.text.as_ref() == Some(&entity)) {
                    e.draft.tag = entity.read(cx).text().to_owned();
                    cx.notify();
                }
            })
            .detach();
            self.text = Some(input);
            self.hex = None;
        }
        self.saved = Some(data);
        self.confirm = None;
        self.failed = false;
    }

    pub(super) fn can_save(&self) -> bool {
        self.saved
            .as_ref()
            .is_some_and(|s| !s.locked() && self.draft != s.style && self.draft.valid())
    }
}

pub(super) fn lock_title() -> String {
    format("serverTag.locked", &[("tier", &api::TIER.to_string())])
}

pub(super) fn hsv(value: u32) -> (f32, f32, f32) {
    crate::ui::rgb_to_hsv((
        ((value >> 16) & 255) as f32 / 255.,
        ((value >> 8) & 255) as f32 / 255.,
        (value & 255) as f32 / 255.,
    ))
}

impl HomeView {
    pub(crate) fn escape_tag_editor(&mut self, cx: &mut Context<Self>) -> bool {
        if self.fuel_escape(cx) {
            return true;
        }
        let Some(e) = self.tag_editor_mut() else { return false };
        if e.saving {
            return true;
        }
        if e.confirm.take().is_some() || e.hex.take().is_some() {
            cx.notify();
            return true;
        }
        false
    }

    pub(super) fn tag_editor_mut(&mut self) -> Option<&mut Editor> {
        self.server_settings
            .as_mut()
            .filter(|s| s.active == "server-tag")?
            .server_tag
            .as_mut()
    }

    pub(super) fn editable_tag(&mut self) -> Option<&mut Editor> {
        self.tag_editor_mut().filter(|e| !e.saving && e.confirm.is_none())
    }

    pub(crate) fn reload_server_tag(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut().filter(|s| s.active == "server-tag") else {
            return;
        };
        let editor = state.server_tag.get_or_insert_with(Editor::default);
        if editor.saving {
            return;
        }
        let guild = state.guild_id.clone();
        let token = crate::navigation::next_request_epoch();
        editor.request = token;
        editor.failed = false;
        self.run_in_background(
            move |client| api::settings(&client, &guild),
            move |this, result, cx| {
                let Some(editor) = this.tag_editor_mut().filter(|e| e.request == token) else {
                    return;
                };
                match result {
                    Ok(data) => editor.display(data, cx),
                    Err(_) => editor.failed = true,
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn confirm_tag(&mut self, action: Option<Action>, cx: &mut Context<Self>) {
        if let Some(editor) = self.tag_editor_mut().filter(|e| !e.saving) {
            if action == Some(Action::Save) && !editor.can_save() {
                return;
            }
            editor.confirm = action;
            editor.hex = None;
            cx.notify();
        }
    }

    pub(super) fn save_server_tag(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_mut().filter(|s| s.active == "server-tag") else {
            return;
        };
        let Some(editor) = state.server_tag.as_mut().filter(|e| !e.saving) else {
            return;
        };
        let (Some(saved), Some(action)) = (&editor.saved, editor.confirm) else {
            return;
        };
        let enabled = action == Action::Save;
        if (enabled && !editor.can_save()) || (!enabled && !saved.has_design()) {
            return;
        }
        let guild = state.guild_id.clone();
        let id = guild.clone();
        let revision = saved.revision.clone();
        let draft = editor.draft.clone();
        let token = crate::navigation::next_request_epoch();
        editor.request = token;
        editor.saving = true;
        self.run_in_background(
            move |client| api::configure(&client, &id, draft, revision, enabled),
            move |this, result, cx| {
                if let Ok(data) = &result {
                    cache::saved_design(&guild, data);
                    this.invalidate_home_panes(cx);
                }
                let Some(editor) = this.tag_editor_mut().filter(|e| e.request == token) else {
                    cx.notify();
                    return;
                };
                editor.saving = false;
                editor.confirm = None;
                match result {
                    Ok(data) => {
                        editor.display(data, cx);
                        this.toast(
                            ToastKind::Success,
                            tr(if enabled {
                                "serverTag.saved"
                            } else {
                                "serverTag.disabled"
                            }),
                            "",
                            cx,
                        );
                    }
                    Err(error) => {
                        let (message, reload) = match error.code.as_deref() {
                            Some("tag_tier_required") => (lock_title(), true),
                            Some("tag_cooldown") => (tr("serverTag.cooldown").to_owned(), false),
                            code if code == Some("tag_changed") || error.status == Some(409) => {
                                (tr("serverTag.stale").to_owned(), true)
                            }
                            _ => (tr("serverTag.error").to_owned(), false),
                        };
                        if reload {
                            this.reload_server_tag(cx);
                        }
                        this.toast(ToastKind::Error, &message, "", cx);
                    }
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn custom_tag_color(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.editable_tag() else { return };
        if e.hex.take().is_none() {
            e.hue = hsv(e.draft.tint()).0;
            let input = cx.new(|cx| {
                let mut input = TextInput::new("#RRGGBB", false, cx).with_max_len(7);
                input.set_text(&e.draft.color, cx);
                input
            });
            cx.subscribe(&input, |this, entity, _: &Edited, cx| {
                if let Some(e) = this.editable_tag().filter(|e| e.hex.as_ref() == Some(&entity)) {
                    let color = format!(
                        "#{}",
                        entity.read(cx).text().trim_start_matches('#').to_ascii_lowercase()
                    );
                    if let Some(value) = api::parse_color(&color) {
                        e.draft.color = color;
                        e.hue = hsv(value).0;
                        cx.notify();
                    }
                }
            })
            .detach();
            e.hex = Some(input);
        }
        cx.notify();
    }

    pub(crate) fn ss_server_tag(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.server_settings.as_ref().is_some_and(|s| s.server_tag.is_none()) {
            self.reload_server_tag(cx);
        }
        let Some(e) = self.tag_editor_mut() else {
            return div().into_any_element();
        };
        if e.failed {
            return div()
                .id("tag-retry")
                .cursor_pointer()
                .text_color(crate::theme::Theme::accent_primary_text())
                .child(tr("serverTag.retry"))
                .on_click(cx.listener(|this, _, _, cx| this.reload_server_tag(cx)))
                .into_any_element();
        }
        if e.saved.is_none() {
            return div().child(tr("common.loading")).into_any_element();
        }
        self.tag_editor_view(cx)
    }
}
