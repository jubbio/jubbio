//! Network-free data for the opt-in settings performance scenarios.
use crate::{
    channel_settings::TagDialog,
    home::{Fetch, HomeView},
    input::TextInput,
    settings_permissions::{PermTarget, PermissionForm, PickerItem, Scope},
    user_settings::devices_page::DeviceConfirm,
    user_settings_modals::SettingsModal,
    user_settings_profile_dialogs::{CropState, ProfileDialog},
};
use gpui::{AppContext, Context, Entity};

pub(super) fn seed_permissions(form: &mut PermissionForm) {
    form.targets = (0..24).map(|index| PermTarget {
        avatar_url: None,
        permission_id: format!("qa-permission-{index}"),
        target_id: format!("qa-role-{index}"),
        target_name: format!("Test rolü {index}"),
        is_role: true,
        base_allow: 1 << 10,
        base_deny: 0,
        allow: 1 << 10,
        deny: 0,
    }).collect();
    form.active_target = Some("qa-permission-0".into());
}

pub(crate) fn text(value: &str, cx: &mut Context<HomeView>) -> Entity<TextInput> {
    cx.new(|cx| {
        let mut input = TextInput::new("", false, cx);
        input.set_text(value, cx);
        input
    })
}

impl HomeView {
    pub(crate) fn bench_load_server_tab(&mut self, tab: &str, step: usize, cx: &mut Context<Self>) {
        match tab {
            "creator-stream" => {
                self.ss_creator_ensure_loaded(cx);
                let state = self.server_settings.as_mut().unwrap().creator.as_mut().unwrap();
                state.request = crate::navigation::next_request_epoch();
                state.loaded = true;
                state.base_channel = "test-yayinci".into();
                state.channel.update(cx, |input, cx| input.set_text(&state.base_channel, cx));
            }
            "onboarding" => self.bench_application_questions(cx),
            "invites" => self.bench_invite_fixture(cx),
            "template" => self.bench_template_fixture(cx),
            "partnership" => {
                self.ss_partnership_ensure_loaded(cx);
                let state = self.server_settings.as_mut().unwrap().partnership.as_mut().unwrap();
                state.loaded = true;
                state.step = step as u8;
                state.partner_type = Some("community".into());
                state.platforms = vec!["twitch".into(), "kick".into()];
                state.follower_count = Some(5_000);
                state.reason.update(cx, |input, cx| input.set_text("Örnek topluluk başvurusu.", cx));
            }
            "members" => {}
            _ => unreachable!(),
        }
    }

    pub(super) fn bench_open_settings_dialog(&mut self, dialog: &str, cx: &mut Context<Self>) -> bool {
        match dialog {
            "avatar-upload" | "cover-upload" => self.profile_open_upload(dialog == "avatar-upload", cx),
            "username" => self.profile_open_username(cx),
            "banner-color" => self.profile_open_color_picker(
                crate::user_settings_profile::ColorTarget::Banner, gpui::point(gpui::px(520.), gpui::px(300.)), cx,
            ),
            "crop" => {
                let image = image::RgbaImage::from_fn(1920, 1080, |x, y| image::Rgba([(x / 8) as u8, (y / 5) as u8, 192, 255]));
                let mut crop = CropState::for_group("benchmark.png".into(), image);
                crop.group = false;
                crop.rotation = 12.0;
                self.settings.as_mut().unwrap().profile_dialog = Some(ProfileDialog::Crop(crop));
            }
            "email" | "email-otp" => {
                self.open_change_email(cx);
                if dialog == "email-otp" {
                    if let Some(SettingsModal::ChangeEmail(state)) = self.settings.as_mut().and_then(|s| s.modal.as_mut()) {
                        state.otp_phase = true;
                        state.email.update(cx, |input, cx| input.set_text("fixture@example.com", cx));
                    }
                }
            }
            "2fa-enable" | "2fa-email" | "2fa-app" | "2fa-activated" => {
                self.open_2fa_enable(cx);
                if let Some(SettingsModal::TwoFaEnable(state)) = self.settings.as_mut().and_then(|s| s.modal.as_mut()) {
                    match dialog {
                        "2fa-email" => state.method = Some("email".into()),
                        "2fa-app" | "2fa-activated" => {
                            state.method = Some("app".into());
                            state.secret = Some("BENCHMARK-FIXTURE".into());
                            state.qr_failed = true;
                            state.activated = dialog == "2fa-activated";
                            state.backup_codes = fixture_codes();
                        }
                        _ => {}
                    }
                }
            }
            "2fa-disable" => self.open_2fa_disable(cx),
            "backup-regenerate" | "backup-display" => {
                self.open_backup_regenerate(cx);
                if dialog == "backup-display" {
                    if let Some(SettingsModal::BackupCodes(state)) = self.settings.as_mut().and_then(|s| s.modal.as_mut()) {
                        state.codes = fixture_codes();
                    }
                }
            }
            "delete-account" => self.open_delete_account(cx),
            "logout" => self.settings.as_mut().unwrap().logout_confirm = true,
            "unblock" => self.settings.as_mut().unwrap().blocked_ui.confirm = Some((42, "Test kullanıcı".into())),
            "disconnect" => self.settings.as_mut().unwrap().connections_ui.confirm = Some(
                crate::rest::connections::ConnectionProvider { id: "fixture".into(), name: "Test bağlantısı".into(), ..Default::default() },
            ),
            "restore-server" => {
                let state = self.settings.as_mut().unwrap();
                state.deleted_ui.servers = Some(Fetch::Ready(vec![crate::rest::guilds::RestorableGuild {
                    id: "qa-guild".into(), name: "Test sunucusu".into(), days_remaining: 20, ..Default::default()
                }]));
                state.deleted_ui.popover = Some(("qa-guild".into(), gpui::point(gpui::px(620.), gpui::px(280.))));
            }
            "device-end-all" | "device-end-one" | "device-remove" => {
                let state = self.settings.as_mut().unwrap();
                state.devices.confirm = match dialog {
                    "device-end-all" => Some(DeviceConfirm::EndAll),
                    "device-end-one" => match &state.sessions {
                        Some(Fetch::Ready(sessions)) => sessions.first().cloned().map(DeviceConfirm::EndSession),
                        _ => None,
                    },
                    _ => match &state.devices.devices {
                        Some(Fetch::Ready(devices)) => devices.first().cloned().map(DeviceConfirm::RemoveDevice),
                        _ => None,
                    },
                };
                if state.devices.confirm.is_none() { return false; }
            }
            "channel-delete" => self.channel_settings.as_mut().unwrap().confirm_delete = true,
            "category-delete" => self.category_settings.as_mut().unwrap().confirm_delete = true,
            "webhook-delete" => self.channel_settings.as_mut().unwrap().webhooks.confirm_delete = Some("1".into()),
            "webhook-edit" => {
                let name = text("Örnek entegrasyon", cx);
                self.channel_settings.as_mut().unwrap().webhooks.edit = Some(crate::channel_settings::WebhookEdit {
                    id: "1".into(), name, channel_id: "qa-chat".into(), preview_url: None,
                    preview_path: None, upload: None, removed: false, saving: false,
                });
            }
            "forum-tag" => {
                let name = text("Yardım", cx);
                let hex = text("#6366f1", cx);
                self.channel_settings.as_mut().unwrap().forum.tag_dialog = Some(TagDialog {
                    editing: None, name, hex, emoji: String::new(), color: "#6366f1".into(), busy: false,
                });
            }
            "channel-permission-picker" | "category-permission-picker" => {
                let scope = if dialog.starts_with("channel") { Scope::Channel } else { Scope::Category };
                let role_search = text("", cx);
                let member_search = text("", cx);
                let form = scope.form_mut(self).unwrap();
                form.picker_open = true;
                form.role_search = Some(role_search);
                form.member_search = Some(member_search);
                form.picker_roles = Some(picker_items("Rol", 30));
                form.picker_members = Some(picker_items("Üye", 120));
            }
            "server-media" => self.server_settings.as_mut().unwrap().upload_picker = Some(crate::server_settings::UploadTarget::General(0)),
            "role-delete" => self.server_settings.as_mut().unwrap().roles.as_mut().unwrap().confirm_delete = Some("everyone".into()),
            "server-delete" => self.ss_sensitive_open(crate::server_settings::sensitive::Purpose::Delete, cx),
            "server-transfer" => self.ss_sensitive_open(crate::server_settings::sensitive::Purpose::Transfer { user: 42 }, cx),
            "owner-picker" => self.bench_owner_picker(cx),
            "audit-action-filter" | "audit-target-filter" => self.bench_audit_filter(dialog == "audit-action-filter", cx),
            "orientation-preview" => self.ss_orientation_open_preview(cx),
            "orientation-answer" | "orientation-task" | "orientation-resource" | "orientation-welcome" | "orientation-accent" => self.bench_orientation_dialog(dialog, cx),
            "app-version" => self.bench_app_version(),
            "invite-create" | "invite-delete" | "invite-edit" => self.bench_invite_dialog(dialog, cx),
            "server-ban" => self.server_settings.as_mut().unwrap().bans.as_mut().unwrap().bench_open_ban(),
            "template-delete" | "template-calendar" => self.bench_template_overlay(dialog, cx),
            "application-question-edit" => self.bench_application_question_editor(cx),
            "member-kick" | "member-role-assign" | "member-role-remove" => self.bench_member_overlay(dialog),
            "emoji-rename" | "emoji-delete" => {
                let name = text("fixture_emoji", cx);
                let state = self.server_settings.as_mut().unwrap().emojis.as_mut().unwrap();
                state.emojis = Some(vec![crate::rest::types::emoji::GuildEmoji {
                    id: "qa-emoji".into(), name: "fixture_emoji".into(), available: true, ..Default::default()
                }]);
                if dialog == "emoji-rename" {
                    state.rename = Some(("qa-emoji".into(), name));
                } else {
                    state.confirm_delete = Some("qa-emoji".into());
                }
            }
            _ => return false,
        }
        true
    }
}

fn fixture_codes() -> Vec<String> {
    (10000000..10000008).map(|code| code.to_string()).collect()
}

fn picker_items(label: &str, count: usize) -> Vec<PickerItem> {
    (0..count).map(|i| PickerItem {
        id: format!("{label}-{i}"),
        name: format!("Test {label} {i}"),
        selected: i < 2,
        disabled: false,
    }).collect()
}
