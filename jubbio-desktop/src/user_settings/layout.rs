//! User settings bindings for the shared settings layout.
use super::*;

impl HomeView {
    /// The settings panel overlay layer, or `None` when closed. Rendered on top of the shell.
    pub fn settings_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.settings.as_ref().filter(|state| !state.hidden)?;
        let active = self.settings.as_ref().unwrap().active;
        self.settings_tab_sync(active, cx);
        let (dirty, saving) = {
            let state = self.settings.as_ref().unwrap();
            (state.dirty, state.saving)
        };

        let (name, avatar, user_id) = self
            .data()
            .map(|data| {
                let me = &data.me;
                (
                    me.display_name
                        .clone()
                        .filter(|n| !n.is_empty())
                        .or_else(|| Some(me.username.clone()).filter(|n| !n.is_empty()))
                        .unwrap_or_else(|| tr("settings.defaultUser").to_string()),
                    me.avatar_url.clone(),
                    me.id,
                )
            })
            .unwrap_or_default();

        let frame = self.settings.as_mut().unwrap().motion.frame(dirty);
        let state = self.settings.as_ref().unwrap();
        let (content_scroll, nav_scroll) = (state.content_scroll.clone(), state.nav_scroll.clone());

        let nav_frozen = self.settings.as_ref().and_then(|state| state.nav_frozen.clone());
        let nav_frozen = match nav_frozen {
            Some(frozen) => frozen,
            None => {
                let frozen = crate::ui::Frozen::new(cx);
                if let Some(state) = self.settings.as_mut() {
                    state.nav_frozen = Some(frozen.clone());
                }
                frozen
            }
        };
        let logout_confirm_open = self.settings.as_ref().is_some_and(|state| state.logout_confirm);
        let tabs = self.settings_panel_tabs(cx);
        page::begin(&content_scroll, active.id());
        let content = self.settings_page_body(active, window, cx);
        let modal = self.settings_modal_layer(window, cx);
        let logout_confirm = self.settings_logout_row(cx);

        let initials: String = name
            .split(' ')
            .filter_map(|word| word.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let title_icon: AnyElement = match avatar.as_deref().and_then(|url| self.images.get(url, 28, cx)) {
            Some(image) => gpui::img(image)
                .size(px(28.0))
                .rounded(px(8.0))
                .object_fit(gpui::ObjectFit::Cover)
                .into_any_element(),
            None => div()
                .text_size(px(12.0))
                .line_height(px(16.0))
                .font(crate::theme::inter(FontWeight::BOLD))
                .text_color(Theme::text_primary())
                .child(SharedString::from(initials))
                .into_any_element(),
        };

        let hide_save = false;
        let version = env!("CARGO_PKG_VERSION");
        let mut panel = crate::ui::setting_panel::SettingPanelLayout::new(crate::ui::setting_panel::labels())
            .rtl(crate::i18n::rtl())
            .title(name)
            .title_icon(title_icon)
            .entity_id(user_id.to_string())
            .tabs(tabs)
            .active(active.id())
            .content(content)
            .scroll_handles(&content_scroll, &nav_scroll)
            .frozen_nav(nav_frozen, u64::from(logout_confirm_open))
            .dirty(dirty)
            .saving(saving)
            .hide_save(hide_save)
            .motion(frame, window)
            .danger(tr("settings.dangerZone").to_string(), logout_confirm.0)
            .footer(crate::i18n::format("settings.appVersion", &[("version", version)]))
            .on_select(std::rc::Rc::new(|id, this, _, cx| {
                if let Some(tab) = Tab::from_id(id) {
                    this.settings_user_select_tab(tab, cx);
                }
            }))
            .on_close(std::rc::Rc::new(|this, _, cx| this.settings_try_close(cx)))
            .on_escape(std::rc::Rc::new(|this, _, cx| {
                this.settings_escape(cx);
            }))
            .on_copy(std::rc::Rc::new(|this, _, cx| this.settings_copy_id(cx)))
            .on_save(std::rc::Rc::new(|this, _, cx| this.settings_save(cx)))
            .on_revert(std::rc::Rc::new(|this, _, cx| this.settings_revert(cx)));
        if let Some(preview) = self.settings_tab_aside(active, cx) {
            panel = panel.sticky_aside(if dirty { 92.0 } else { 24.0 }, preview);
            if active == Tab::Profile {
                panel = panel.sticky_width(crate::user_settings_profile::PREVIEW_WIDTH);
            }
        }
        if let Some(modal) = modal {
            panel = panel.overlay(modal);
        }
        if let Some(confirm) = logout_confirm.1 {
            panel = panel.overlay(confirm);
        }
        if let Some(confirm) = self.blocked_group_dialog(cx) {
            panel = panel.overlay(confirm);
        }
        if let Some(confirm) = self.fuel_withdrawal_dialog(cx) {
            panel = panel.overlay(confirm);
        }
        if let Some(dialog) = self.profile_dialog_layer(window, cx) {
            panel = panel.overlay(dialog);
        }
        if let Some(layer) = self.voice_capture_layer(cx) {
            panel = panel.overlay(layer);
        }
        Some(panel.render(cx))
    }

    /// The web `tabs` memo as panel tabs (icons, groups, privacy sub-items).
    fn settings_panel_tabs(&mut self, cx: &mut Context<Self>) -> Vec<crate::ui::setting_panel::PanelTab> {
        use crate::ui::setting_panel::{PanelIcon, PanelTab};
        TABS.iter()
            .map(|tab| {
                let (path, size) = tab.icon();
                PanelTab {
                    id: tab.id(),
                    label: tab.label(),
                    icon: match tab.icon_image() {
                        Some(url) => PanelIcon::Image(self.images.get(url, 24, cx), size),
                        None => PanelIcon::Svg(path, size),
                    },
                    group: tab.group(),
                    sub_items: tab.sub_items().iter().map(|(id, key)| (*id, crate::i18n::tr(key).to_owned())).collect(),
                    hide_title: false,
                    premium: false,
                    badge: if *tab == Tab::Fuel && self.stores.fuel_attention {
                        crate::ui::setting_panel::PanelBadge::Unread(1)
                    } else {
                        Default::default()
                    },
                }
            })
            .collect()
    }

    /// The red logout row (`renderDeleteButton`) and, while asked, its confirm dialog.
    fn settings_logout_row(&mut self, cx: &mut Context<Self>) -> (AnyElement, Option<AnyElement>) {
        let row = jubbio_ui::DangerButton::new("settings-logout", tr("settings.logout"))
            .icon("icons/solar-logout-2-bold-duotone.svg")
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(state) = this.settings.as_mut() {
                    state.logout_confirm = true;
                    cx.notify();
                }
            }))
            .into_any_element();
        let asking = self.settings.as_ref().is_some_and(|s| s.logout_confirm);
        let confirm = asking.then(|| {
            let dismiss = cx.entity();
            crate::ui::ConfirmDialog::new("settings-logout-confirm", tr("settings.logoutConfirmTitle"))
                .icon("icons/solar-logout-2-bold-duotone.svg")
                .subtitle(tr("settings.logoutConfirmSubtitle"))
                .description(tr("settings.logoutConfirmDesc"))
                .confirm_label(tr("settings.logoutConfirmTitle"))
                .cancel_label(tr("settings.logoutCancel"))
                .danger()
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |this, cx| {
                        if let Some(state) = this.settings.as_mut() {
                            state.logout_confirm = false;
                            cx.notify();
                        }
                    });
                })
                .on_cancel(cx.listener(|this, _, _, cx| {
                    if let Some(state) = this.settings.as_mut() {
                        state.logout_confirm = false;
                        cx.notify();
                    }
                }))
                .on_confirm(cx.listener(|this, _, _, cx| {
                    this.settings = None;
                    this.sign_out(cx);
                }))
                .into_any_element()
        });
        (row, confirm)
    }

    /// Web `handleSelect`: a dirty page blocks the change with a shake and a warning toast.
    pub(crate) fn settings_user_select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if self.settings_block_if_dirty(cx) {
            return;
        }
        self.settings_select_tab(tab, cx);
    }

    /// Shakes the card, flashes the unsaved bar and warns when the page has unsaved changes.
    fn settings_block_if_dirty(&mut self, cx: &mut Context<Self>) -> bool {
        if self.settings.as_ref().is_some_and(|s| s.saving) {
            return true;
        }
        let dirty = self.settings.as_ref().is_some_and(|s| s.dirty);
        if dirty {
            if let Some(state) = self.settings.as_mut() {
                state.motion.warn();
            }
            self.toast(
                crate::auth::ToastKind::Warning,
                tr("settings.unsavedWarning").as_ref(),
                "",
                cx,
            );
            cx.notify();
        }
        dirty
    }

    /// Close (X, backdrop, ESC): blocked while dirty.
    pub(crate) fn settings_try_close(&mut self, cx: &mut Context<Self>) {
        // The shortcut editor consumes the next click (React blocks the left button with a toast).
        if crate::user_settings_voice::capture_active(self.settings.as_ref()) || crate::overlay::page::capture_active(self.settings.as_ref()) {
            return;
        }
        if self.settings_block_if_dirty(cx) {
            return;
        }
        // Consume the return only on a real close, never when a dirty form
        // prevented closing, a nested dialog was dismissed, or the user logged out.
        let discovery = self.settings.as_mut().and_then(|state| state.discovery_return.take());
        self.close_settings(cx);
        if let Some(epoch) = discovery {
            self.recheck_discovery_requirements(epoch, cx);
        }
    }

    /// ESC: the open sub-modal first, then the panel.
    pub(crate) fn settings_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.settings.as_ref() else {
            return false;
        };
        if state.hidden {
            // only the security dialog of the restriction page takes the key
            if state.modal.is_some() {
                self.close_modal(cx);
                return true;
            }
            return false;
        }
        let active = state.active;
        // Escape on a waiting shortcut editor only cancels it
        if crate::user_settings_voice::capture_active(Some(state)) {
            self.voice_cancel_capture(cx);
        } else if self.message_ui.emoji_picker.is_some() {
            self.message_ui.emoji_picker = None;
            cx.notify();
        } else if state.profile_dialog.is_some() {
            self.profile_close_dialog(cx);
        } else if state.modal.is_some() {
            self.close_modal(cx);
        } else if state.logout_confirm {
            if let Some(state) = self.settings.as_mut() {
                state.logout_confirm = false;
            }
            cx.notify();
        } else if active == Tab::BlockedUsers && self.blocked_escape(cx) {
            return true;
        } else if active == Tab::Fuel && self.settings_fuel_escape(cx) {
            return true;
        } else {
            self.settings_try_close(cx);
        }
        true
    }

    fn settings_copy_id(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.data().map(|data| data.me.id.to_string()) else {
            return;
        };
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(id.clone()));
        if let Some(state) = self.settings.as_mut() {
            state.motion.copied();
        }
        let message = crate::i18n::format("settings.idCopied", &[("type", crate::i18n::tr("settings.entityUser"))]);
        self.toast(crate::auth::ToastKind::Success, &message, &id, cx);
        cx.notify();
    }

    }
