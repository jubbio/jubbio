//! The group DM owner can edit members, name and avatar from the header's pen button.
//!
//! The candidate list is the create-group picker's (`create_group.rs`): friends plus DM
//! participants, minus the current members and the signed-in user. A picked avatar (5MB limit) goes
//! through the shared image cropper (`ImageCropModal`, aspect 1) before it is previewed and uploaded.
use crate::create_group::{User, MAX_MEMBERS};
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::settings_model::Patch;
use crate::theme::{alpha, tw, Theme};
use crate::ui::dialog::{dialog_description, dialog_title, Dialog};
use crate::ui::icon;
use gpui::{
    div, prelude::*, px, uniform_list, AnyElement, Context, Entity, FontWeight, SharedString, UniformListScrollHandle,
};

const MAX_AVATAR_BYTES: u64 = 5 * 1024 * 1024;
const MAX_NAME: usize = 50;

#[derive(Clone)]
struct EditMember {
    id: i64,
    name: String,
    avatar: Option<String>,
}

impl From<&crate::app_api::DMParticipant> for EditMember {
    fn from(person: &crate::app_api::DMParticipant) -> Self {
        Self {
            id: person.user_id,
            name: if person.display_name.is_empty() {
                person.username.clone()
            } else {
                person.display_name.clone()
            },
            avatar: person.avatar_url.clone(),
        }
    }
}

/// Open/close + transient state of the edit-group dialog.
pub struct EditGroupState {
    pub(crate) channel: String,
    pub(crate) access: crate::chat::conversation_tools::Access,
    me: i64,
    base_name: String,
    icon: Option<String>,
    members: Vec<EditMember>,
    /// 0 = members, 1 = details.
    step: u8,
    search: Entity<TextInput>,
    query: String,
    name: Entity<TextInput>,
    name_text: String,
    /// Newly selected users, in click order.
    selected: Vec<i64>,
    /// The cropped avatar and its preview.
    avatar_upload: Option<std::sync::Arc<crate::rest::Upload>>,
    avatar_preview: Option<std::sync::Arc<gpui::RenderImage>>,
    /// `ImageCropModal` over the dialog while an image is being cropped.
    crop: Option<crate::user_settings_profile_dialogs::CropState>,
    avatar_removed: bool,
    loading: bool,
    remove_target: Option<(i64, String)>,
    removing: bool,
    list_scroll: UniformListScrollHandle,
}

impl HomeView {
    pub(crate) fn owned_group_dm(&self) -> Option<(&crate::app_api::DMChannel, i64)> {
        let data = self.data()?;
        let dm = data.dms.get(self.dm.as_ref()?.index)?;
        let me = data.me.id;
        (dm.is_group && me > 0 && dm.owner_id == Some(me)).then_some((dm, me))
    }

    pub(crate) fn open_edit_group(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.group_editor_state(cx) else { return };
        self.edit_group = Some(editor);
        self.load_group_members(cx);
        self.refresh_group_rights(cx);
        cx.notify();
    }

    pub(crate) fn group_editor_state(&self, cx: &mut Context<Self>) -> Option<EditGroupState> {
        let (dm, me) = self.owned_group_dm()?;
        let members: Vec<EditMember> = self.dm.as_ref()
            .and_then(|state| state.group_members.as_ref())
            .filter(|group| group.channel == dm.channel_id && !group.users.is_empty())
            .map(|group| &group.users)
            .unwrap_or(&dm.participants)
            .iter()
            .map(EditMember::from)
            .collect();
        let base_name = dm.name.clone().unwrap_or_default();
        let icon = dm.icon.clone();
        let channel = dm.channel_id.clone();

        let search = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("groupDM.searchFriendsShort"), false, cx)
                .with_placeholder_alpha(1.0)
                .with_text_size(14.0)
        });
        let name = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("groupDM.groupNameInputPlaceholder"), false, cx)
                .with_max_len(MAX_NAME)
                .with_text_size(14.0)
                .with_placeholder_alpha(1.0)
        });
        name.update(cx, |input, cx| input.set_text(&base_name, cx));
        cx.subscribe(&search, |this, input, _: &Edited, cx| {
            if let Some(state) = this.edit_group.as_mut().filter(|state| state.search == input) {
                state.query = input.read(cx).text().to_lowercase();
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&name, |this, input, _: &Edited, cx| {
            if let Some(state) = this.edit_group.as_mut().filter(|state| state.name == input) {
                state.name_text = input.read(cx).text().to_owned();
                cx.notify();
            }
        })
        .detach();

        Some(EditGroupState {
            channel,
            access: Default::default(),
            me,
            name_text: base_name.clone(),
            base_name,
            icon,
            members,
            step: 0,
            search,
            query: String::new(),
            name,
            selected: Vec::new(),
            avatar_upload: None,
            avatar_preview: None,
            crop: None,
            avatar_removed: false,
            loading: false,
            remove_target: None,
            removing: false,
            list_scroll: UniformListScrollHandle::new(),
        })
    }

    pub(crate) fn sync_group_editor_members(
        &mut self,
        channel: &str,
        members: &[crate::app_api::DMParticipant],
        owner: Option<i64>,
    ) {
        let Some(editor) = self.edit_group.as_mut().filter(|editor| editor.channel == channel) else {
            return;
        };
        if owner != Some(editor.me) {
            self.edit_group = None;
            return;
        }
        editor.members = members.iter().map(EditMember::from).collect();
        editor.selected.retain(|id| !editor.members.iter().any(|member| member.id == *id));
    }

    pub(crate) fn close_edit_group(&mut self, cx: &mut Context<Self>) {
        if self.edit_group.take().is_some() {
            cx.notify();
        }
    }

    pub(crate) fn edit_group_toggle(&mut self, id: i64, cx: &mut Context<Self>) {
        if !self.can_manage_group_editor() || self.known_group_bot(id) { return; }
        let max = MAX_MEMBERS;
        let Some(state) = self.edit_group.as_mut() else { return };
        if let Some(position) = state.selected.iter().position(|selected| *selected == id) {
            state.selected.remove(position);
            cx.notify();
            return;
        }
        if state.members.len() + state.selected.len() >= max {
            let message = crate::i18n::format("groupDM.maxMembersError", &[("max", &max.to_string())]);
            self.toast(crate::auth::ToastKind::Error, &message, "", cx);
            return;
        }
        state.selected.push(id);
        cx.notify();
    }

    pub(crate) fn edit_group_cancel_remove(&mut self, cx: &mut Context<Self>) {
        if let Some(state) = self.edit_group.as_mut().filter(|state| !state.removing) {
            state.remove_target = None;
            cx.notify();
        }
    }

    pub(crate) fn edit_group_remove(&mut self, user: i64, cx: &mut Context<Self>) {
        if !self.can_remove_group_member(user) { return; }
        let Some(state) = self.edit_group.as_mut() else { return };
        if state.removing || state.me == user
            || !state.members.iter().any(|member| member.id == user)
        {
            return;
        }
        let channel = state.channel.clone();
        let draft = state.name.clone();
        state.removing = true;
        cx.notify();
        let target = channel.clone();
        self.run_in_background(
            move |api| crate::rest::dm::remove_group_dm_member(&api, &target, user).map(|_| ()),
            move |this, result, cx| {
                if let Some(state) = this.edit_group.as_mut().filter(|state| state.name == draft) {
                    state.removing = false;
                    if result.is_ok() {
                        state.remove_target = None;
                        state.members.retain(|member| member.id != user);
                    }
                    cx.notify();
                }
                if result.is_ok() && this.open_scope() == Some((None, channel.clone())) {
                    this.load_group_members(cx);
                }
                this.invalidate_group_rights(&channel, cx);
            },
            cx,
        );
    }

    /// Picks an avatar image (native file picker), checks the 5MB limit and opens the cropper (`ImageCropModal`, aspect 1).
    pub(crate) fn edit_group_pick_avatar(&mut self, cx: &mut Context<Self>) {
        if !self.can_manage_group_editor() { return; }
        let Some(draft) = self.edit_group.as_ref().map(|state| state.name.clone()) else { return };
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
            filters: crate::chat::composer_filters::image(),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let too_large = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0) > MAX_AVATAR_BYTES;
            if too_large {
                let _ = this.update(cx, |this, cx| {
                    if this.edit_group.as_ref().is_some_and(|state| state.name == draft) {
                        this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("groupDM.fileTooLarge"), "", cx);
                    }
                });
                return;
            }
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("group-avatar.png").to_owned();
            let decoded = cx
                .background_spawn(async move { image::open(&path).map(|image| image.to_rgba8()).map_err(|error| error.to_string()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(state) = this.edit_group.as_mut().filter(|state| state.name == draft) else { return };
                match decoded {
                    Ok(image) => {
                        state.crop = Some(crate::user_settings_profile_dialogs::CropState::for_group(name, image));
                        cx.notify();
                    }
                    Err(_) => this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("groupDM.errorOccurred"), "", cx),
                }
            });
        })
        .detach();
    }

    pub(crate) fn edit_group_remove_avatar(&mut self, cx: &mut Context<Self>) {
        if !self.can_manage_group_editor() { return; }
        if let Some(state) = self.edit_group.as_mut() {
            state.avatar_upload = None;
            state.avatar_preview = None;
            state.avatar_removed = state.icon.is_some();
            cx.notify();
        }
    }

    /// Saves the changed name / avatar and the newly added recipients, like React’s
    /// `handleSave`. No change closes the dialog without a request.
    pub(crate) fn edit_group_save(&mut self, cx: &mut Context<Self>) {
        if !self.can_manage_group_editor() { return; }
        let Some(state) = self.edit_group.as_ref() else { return };
        if state.loading {
            return;
        }
        let channel = state.channel.clone();
        let draft = state.name.clone();
        let mut payload = crate::rest::dm::UpdateGroupDMPayload::default();
        let name = state.name_text.trim();
        if !name.is_empty() && name != state.base_name.as_str() {
            payload.name = Some(name.to_owned());
        }
        if let Some(upload) = state.avatar_upload.clone() {
            payload.avatar = Patch::Set(Some((*upload).clone()));
        } else if state.avatar_removed {
            payload.avatar = Patch::Set(None);
        }
        if !state.selected.is_empty() {
            if state.selected.iter().any(|id| self.known_group_bot(*id)) { return; }
            payload.add_recipients = Some(state.selected.clone());
        }
        if payload.name.is_none() && payload.avatar.is_unset() && payload.add_recipients.is_none() {
            self.close_edit_group(cx);
            return;
        }
        if let Some(state) = self.edit_group.as_mut() {
            state.loading = true;
        }
        cx.notify();
        let target = channel.clone();
        self.run_in_background(
            move |api| crate::rest::dm::update_group_dm(&api, &target, &payload),
            move |this, result, cx| {
                if let Ok(resp) = result {
                    if this.edit_group.as_ref().is_some_and(|state| state.name == draft) {
                        this.close_edit_group(cx);
                    }
                    // No list refetch: the response patches the row (the gateway's `dm_updated`
                    // does the same), then the open header + member sidebar are rebuilt.
                    if let Some(dm) = this.data_mut().and_then(|d| d.dms.iter_mut().find(|dm| dm.channel_id == resp.channel_id)) {
                        dm.name = Some(resp.name);
                        dm.icon = resp.icon;
                    }
                    if this.open_scope() == Some((None, channel)) {
                        this.load_group_members(cx);
                    }
                    cx.notify();
                    return;
                }
                // A recipient's opt-out is already shown by API feedback and does not change ownership.
                if result.is_err_and(|error| error.code.as_deref() != Some("GROUP_REENTRY_BLOCKED")) {
                    this.invalidate_group_rights(&channel, cx);
                }
                if let Some(state) = this.edit_group.as_mut().filter(|state| state.name == draft) {
                    state.loading = false;
                    cx.notify();
                }
            },
            cx,
        );
    }

    /// The whole dialog overlay: the edit card and (when removing) its confirm on top.
    pub(crate) fn edit_group_layer(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.edit_group.as_ref()?;
        let (group, owner) = self.owned_group_dm()?;
        if state.channel != group.channel_id || state.me != owner {
            return None;
        }
        // Keep one dialog, focus scope and scroll position throughout the access check.
        let allowed = self.can_manage_group_editor();
        let checking = !allowed && state.access.request.is_some();
        let retry = !allowed && !checking;
        let step = state.step;
        let members = state.members.clone();
        let selected = state.selected.clone();
        let query = state.query.clone();
        let has_query = !query.is_empty();
        let icon = state.icon.clone();
        let avatar_preview = state.avatar_preview.clone();
        let avatar_removed = state.avatar_removed;
        let loading = state.loading;
        let removing = state.removing;
        let remove_target = state.remove_target.clone();
        let me = state.me;
        let search = state.search.clone();
        let clear_search = state.search.clone();
        let name_input = state.name.clone();
        let focus_name = state.name.clone();
        let focus_search = state.search.clone();
        let list_scroll = state.list_scroll.clone();
        let this = cx.entity();

        let header = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .px(px(16.0))
            .py(px(16.0))
            .pr(px(56.0))
            .border_b_1()
            .border_color(Theme::border_subtle())
            .child(dialog_title(crate::i18n::tr("groupDM.editGroup"), 18.0))
            .child(dialog_description(
                crate::i18n::tr("groupDM.editGroupDescOwner"),
                14.0,
            ));

        let tabs = {
            div().px(px(16.0)).py(px(12.0)).child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .p(px(4.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .child(edit_tab(
                        "edit-group-tab-members",
                        crate::i18n::tr("groupDM.members"),
                        step == 0,
                        cx.listener(|this, _, _, cx| {
                            if let Some(state) = this.edit_group.as_mut() {
                                state.step = 0;
                            }
                            cx.notify();
                        }),
                    ))
                    .child(edit_tab(
                        "edit-group-tab-details",
                        crate::i18n::tr("groupDM.details"),
                        step == 1,
                        cx.listener(|this, _, _, cx| {
                            if let Some(state) = this.edit_group.as_mut() {
                                state.step = 1;
                            }
                            cx.notify();
                        }),
                    )),
            )
        };

        let body = if step == 1 {
            self.edit_group_details(
                icon.as_deref(),
                avatar_preview,
                avatar_removed,
                name_input,
                focus_name,
                cx,
            )
        } else {
            self.edit_group_members(
                &members,
                &selected,
                &query,
                has_query,
                me,
                search,
                clear_search,
                focus_search,
                list_scroll,
                cx,
            )
        };

        let form = div()
            .relative()
            .flex()
            .flex_col()
            .child(tabs)
            .child(body)
            .when(!allowed, |form| {
                form.opacity(0.6).child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                )
            });

        let footer = div()
            .flex()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .child(
                crate::ui::DialogButton::new("edit-group-cancel", crate::i18n::tr("groupDM.cancel"))
                    .compact(40.0, 14.0)
                    .on_click(cx.listener(|this, _, _, cx| this.close_edit_group(cx))),
            )
            .child(
                crate::ui::DialogButton::new(
                    if retry { "access-retry" } else { "edit-group-save" },
                    if checking || loading {
                        SharedString::default()
                    } else if retry {
                        SharedString::from(crate::i18n::tr("conversation.retry").to_owned())
                    } else {
                        SharedString::from(crate::i18n::tr("groupDM.save").to_owned())
                    },
                )
                .compact(40.0, 14.0)
                .primary()
                .busy(loading || checking)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if retry {
                        this.refresh_group_rights(cx);
                    } else {
                        this.edit_group_save(cx);
                    }
                })),
            );

        let dialog = Dialog::new("edit-group-dm")
            .max_width(448.0)
            .on_dismiss(move |_, cx| {
                this.update(cx, |view, cx| view.close_edit_group(cx));
            })
            .child(header)
            .child(form)
            .child(footer);

        // This is a sibling of the shell in a flex row. A flow wrapper collapses to
        // the deferred backdrop's padding width and clips the entire editor.
        let mut layer = div().absolute().inset_0().size_full().child(dialog);
        if self.edit_group.as_ref().is_some_and(|state| state.crop.is_some()) {
            layer = layer.child(self.crop_dialog(window, cx));
        }
        if let Some((user, name)) = remove_target.filter(|_| allowed) {
            let description = crate::i18n::format("groupDM.removeMemberDesc", &[("name", &name)]);
            let close = cx.entity();
            let confirm =
                crate::ui::ConfirmDialog::new("edit-group-remove", crate::i18n::tr("groupDM.removeMemberTitle"))
                    .description(description)
                    .subject(name)
                    .icon("icons/solar-user-minus-bold-duotone.svg")
                    .danger()
                    .confirm_label(crate::i18n::tr("groupDM.removeMemberConfirm"))
                    .loading(removing)
                    .cancel_disabled(removing)
                    .disabled_reason(crate::i18n::tr("auth.pleaseWait"))
                    .on_dismiss(move |_, cx| {
                        close.update(cx, |view, cx| view.edit_group_cancel_remove(cx));
                    })
                    .on_cancel(cx.listener(|this, _, _, cx| this.edit_group_cancel_remove(cx)))
                    .on_confirm(cx.listener(move |this, _, _, cx| this.edit_group_remove(user, cx)))
                    .into_any_element();
            layer = layer.child(confirm);
        }
        Some(layer.into_any_element())
    }

    #[allow(clippy::too_many_arguments)]
    fn edit_group_members(
        &mut self,
        members: &[EditMember],
        selected: &[i64],
        query: &str,
        has_query: bool,
        me: i64,
        search: Entity<TextInput>,
        clear_search: Entity<TextInput>,
        focus_search: Entity<TextInput>,
        list_scroll: UniformListScrollHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Current member pills.
        let mut pills = div().flex().flex_wrap().gap(px(6.0));
        for member in members {
            let is_me = member.id == me;
            let face = self.avatar(member.avatar.as_deref(), &member.name, 20.0, 10.0, cx);
            let face = crate::profile_effects::avatar(member.id, 20., face, false);
            let user = member.id;
            let removable = self.can_remove_group_member(user);
            let user_name = member.name.clone();
            pills = pills.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .max_w_full()
                    .pl(px(4.0))
                    .pr(px(6.0))
                    .py(px(4.0))
                    .rounded_full()
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .child(
                        div()
                            .size(px(20.0))
                            .flex_none()
                            .overflow_hidden()
                            .rounded_full()
                            .child(face),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .min_w_0()
                            .truncate()
                            .child(SharedString::from(member.name.clone())),
                    )
                    .when(is_me, |pill| {
                        pill.child(icon("icons/solar-crown-bold-duotone.svg", 12.0, tw::amber_400()))
                    })
                    .when(!is_me && !removable, |pill| pill.child(div().size(px(16.)).flex_none()))
                    .when(!is_me && removable, |pill| {
                        pill.child(
                            div()
                                .id(SharedString::from(format!("edit-group-remove-{user}")))
                                .size(px(16.0))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .cursor_pointer()
                                .hover(|style| style.bg(alpha(tw::red_500(), 0.15)))
                                .child(icon("icons/lucide-x.svg", 12.0, Theme::text_muted()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(state) = this.edit_group.as_mut() {
                                        state.remove_target = Some((user, user_name.clone()));
                                    }
                                    cx.notify();
                                })),
                        )
                    }),
            );
        }

        let members_block = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(crate::i18n::format(
                        "groupDM.currentMembers",
                        &[("count", &members.len().to_string())],
                    ))),
            )
            // Two rows, then scroll. A late roster refresh cannot move the search field.
            .child(div().id("edit-group-current-members").h(px(66.)).overflow_y_scroll().child(pills));

        // Search field.
        let field = crate::ui::Input::new("edit-group-search")
            .height(36.0)
            .icon("icons/solar-magnifer-bold-duotone.svg")
            .when_some(Some(focus_search), |field, input| {
                field.on_press(move |_, window, cx| input.read(cx).focus(window))
            })
            .children(Some(search))
            .into_div()
            .rounded(px(12.0))
            .when(has_query, |field| {
                field.child(
                    div()
                        .id("edit-group-search-clear")
                        .flex_none()
                        .cursor_pointer()
                        .child(icon("icons/lucide-x.svg", 16.0, Theme::text_muted()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            clear_search.update(cx, |input, cx| input.clear(cx));
                            if let Some(state) = this.edit_group.as_mut() {
                                state.query.clear();
                            }
                            cx.notify();
                        })),
                )
            });

        // Candidates: the create-group directory minus current members and me.
        let member_ids: std::collections::HashSet<i64> = members.iter().map(|member| member.id).collect();
        let users = self.create_group_users();
        let candidates: Vec<User> = users
            .into_iter()
            .filter(|user| !member_ids.contains(&user.id) && user.id != me && !self.known_group_bot(user.id))
            .filter(|user| {
                query.is_empty()
                    || user.name.to_lowercase().contains(query)
                    || user.username.to_lowercase().contains(query)
            })
            .collect();

        let count = candidates.len();
        let list: AnyElement = if candidates.is_empty() {
            div()
                .h(px(256.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .py(px(32.0))
                .px(px(16.0))
                .child(icon("icons/solar-ghost-bold-duotone.svg", 48.0, Theme::text_muted()))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(Theme::text_tertiary())
                        .child(SharedString::from(crate::i18n::tr("groupDM.noFriendsToAdd"))),
                )
                .child(
                    div()
                        .max_w(px(320.0))
                        .text_center()
                        .text_size(px(12.0))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(crate::i18n::tr(if has_query {
                            "groupDM.noFriendsSearchHint"
                        } else {
                            "groupDM.allFriendsInGroup"
                        }))),
                )
                .into_any_element()
        } else {
            let list = uniform_list(
                "edit-group-user-list",
                candidates.len(),
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    let selected = this
                        .edit_group
                        .as_ref()
                        .map(|state| state.selected.clone())
                        .unwrap_or_default();
                    let current = this
                        .edit_group
                        .as_ref()
                        .map(|state| state.members.len())
                        .unwrap_or_default();
                    range
                        .map(|index| {
                            let user = &candidates[index];
                            let checked = selected.contains(&user.id);
                            let disabled = !checked && current + selected.len() >= MAX_MEMBERS;
                            this.edit_group_user_row(user, checked, disabled, index + 1 == count, cx)
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(list_scroll.clone())
            .size_full();
            div()
                .relative()
                .h(px(256.0))
                .overflow_hidden()
                .child(list)
                .child(crate::ui::scrollbar(
                    "edit-group-user-scrollbar",
                    crate::ui::ScrollMetrics::from_uniform(&list_scroll),
                    crate::ui::ScrollTarget::Uniform(list_scroll.clone()),
                ))
                .into_any_element()
        };

        let count_line = (!selected.is_empty()).then(|| {
            div()
                .px(px(12.0))
                .py(px(10.0))
                .border_b_1()
                .border_color(Theme::border_subtle())
                .text_size(px(12.0))
                .text_color(Theme::text_tertiary())
                .child(SharedString::from(crate::i18n::format(
                    "groupDM.selectedCount",
                    &[
                        ("current", &(members.len() + selected.len()).to_string()),
                        ("max", &MAX_MEMBERS.to_string()),
                    ],
                )))
        });

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .child(members_block)
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(crate::i18n::tr("groupDM.addMembers"))),
            )
            .child(field)
            .child(
                div()
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .overflow_hidden()
                    .children(count_line)
                    .child(list),
            )
            .into_any_element()
    }

    fn edit_group_user_row(
        &mut self,
        user: &User,
        checked: bool,
        disabled: bool,
        last: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = user.id;
        let face = self.avatar(user.avatar.as_deref(), &user.name, 32.0, 12.0, cx);
        let face = crate::profile_effects::avatar(user.id, 32., face, false);
        let group = SharedString::from(format!("edit-group-row-{id}"));
        div()
            .id(SharedString::from(format!("edit-group-row-click-{id}")))
            .group(group.clone())
            .h(px(56.0))
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(12.0))
            .when(!last, |row| row.border_b_1().border_color(Theme::border_subtle()))
            .when(disabled, |row| row.opacity(0.5))
            .when(!disabled, |row| {
                row.cursor_pointer().hover(|style| style.bg(Theme::interactive_muted()))
            })
            .child(
                div()
                    .size(px(36.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_2()
                    .border_color(Theme::border_default())
                    .child(div().size(px(32.0)).overflow_hidden().rounded_full().child(face)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(user.name.clone())),
                            )
                            .when(!user.is_friend, |row| {
                                row.child(
                                    div()
                                        .flex_none()
                                        .h(px(16.0))
                                        .px(px(5.0))
                                        .flex()
                                        .items_center()
                                        .rounded(px(4.0))
                                        .bg(alpha(Theme::surface_inset(), 0.5))
                                        .child(
                                            div().text_size(px(10.0)).text_color(Theme::text_tertiary()).child("DM"),
                                        ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(format!("@{}", user.username))),
                    ),
            )
            .child(crate::ui::Checkbox::new(
                SharedString::from(format!("edit-group-check-{id}")),
                checked,
            ))
            .when(!disabled, |row| {
                row.on_click(cx.listener(move |this, _, _, cx| this.edit_group_toggle(id, cx)))
            })
            .into_any_element()
    }

    fn edit_group_details(
        &mut self,
        group_icon: Option<&str>,
        avatar_preview: Option<std::sync::Arc<gpui::RenderImage>>,
        avatar_removed: bool,
        name_input: Entity<TextInput>,
        focus_name: Entity<TextInput>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let preview = avatar_preview.is_some() || (!avatar_removed && group_icon.is_some());
        // Local picked file (decoded by the image pipeline) or the current group icon.
        let picture: AnyElement = if let Some(image) = avatar_preview {
            gpui::img(image)
                .size_full()
                .rounded(px(10.0))
                .object_fit(gpui::ObjectFit::Cover)
                .into_any_element()
        } else if preview {
            self.avatar_shaped(group_icon, "group", 80.0, 28.0, Some(12.0), cx)
        } else {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(alpha(Theme::surface_inset(), 0.4))
                .child(icon("icons/solar-gallery-bold-duotone.svg", 40.0, Theme::text_muted()))
                .into_any_element()
        };

        let avatar_tile = div()
            .id("edit-group-avatar")
            .size(px(80.0))
            .rounded(px(12.0))
            .overflow_hidden()
            .border_2()
            .border_color(Theme::border_subtle())
            .cursor_pointer()
            .hover(|style| style.border_color(Theme::border_default()))
            .child(picture)
            .on_click(cx.listener(|this, _, _, cx| this.edit_group_pick_avatar(cx)));
        let mut avatar_frame = div().relative().child(avatar_tile);
        if preview {
            avatar_frame = avatar_frame.child(
                div()
                    .id("edit-group-avatar-remove")
                    .absolute()
                    .top(px(-8.0))
                    .right(px(-8.0))
                    .size(px(24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(tw::red_500())
                    .hover(|style| style.bg(tw::red_600()))
                    .cursor_pointer()
                    .child(icon("icons/lucide-x.svg", 12.0, tw::white()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.edit_group_remove_avatar(cx);
                    })),
            );
        }

        let avatar_section = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.0))
            .pt(px(8.0))
            .child(avatar_frame)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font(crate::theme::inter(FontWeight::MEDIUM))
                            .text_color(Theme::text_secondary())
                            .child(SharedString::from(crate::i18n::tr("groupDM.groupAvatar"))),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(Theme::text_muted())
                            .child(SharedString::from(crate::i18n::tr("groupDM.groupAvatarHint"))),
                    ),
            );

        let name_section = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .font(crate::theme::inter(FontWeight::MEDIUM))
                    .text_color(Theme::text_secondary())
                    .child(SharedString::from(crate::i18n::tr("groupDM.groupNameLabel"))),
            )
            .child(
                crate::ui::Input::new("edit-group-name")
                    .height(40.0)
                    .when_some(Some(focus_name), |field, input| {
                        field.on_press(move |_, window, cx| input.read(cx).focus(window))
                    })
                    .children(Some(name_input))
                    .into_div()
                    .rounded(px(12.0)),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(crate::i18n::tr("groupDM.groupNameChangeHint"))),
            );

        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .px(px(16.0))
            .py(px(12.0))
            .child(avatar_section)
            .child(name_section)
            .into_any_element()
    }
}

fn edit_tab(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex_1()
        .h(px(32.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .text_size(px(14.0))
        .font(crate::theme::inter(FontWeight::MEDIUM))
        .text_color(if active {
            Theme::text_primary()
        } else {
            Theme::text_tertiary()
        })
        .when(active, |tab| tab.bg(alpha(Theme::surface_inset(), 0.6)))
        .when(!active, |tab| {
            tab.cursor_pointer()
                .hover(|style| style.text_color(Theme::text_secondary()))
        })
        .on_click(on_click)
        .child(SharedString::from(label))
        .into_any_element()
}

impl EditGroupState {
    pub(crate) fn crop_open(&self) -> bool {
        self.crop.is_some()
    }
}

/// The crop of the open dialog, if any (the crop dialog works on it).
pub(crate) fn crop_of(state: &mut EditGroupState) -> Option<&mut crate::user_settings_profile_dialogs::CropState> {
    state.crop.as_mut()
}

/// Drops the crop; `true` when there was one.
pub(crate) fn close_crop(state: &mut EditGroupState) -> bool {
    state.crop.take().is_some()
}

/// The cropped avatar arrives: it replaces the picked / current one.
pub(crate) fn set_cropped(state: &mut EditGroupState, upload: std::sync::Arc<crate::rest::Upload>, preview: std::sync::Arc<gpui::RenderImage>) {
    state.avatar_upload = Some(upload);
    state.avatar_preview = Some(preview);
    state.avatar_removed = false;
}
