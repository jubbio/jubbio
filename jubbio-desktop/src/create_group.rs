//! The "new group" dialog (`components/app/CreateGroupDM.tsx`,
//! `jubbio-native/ui/create_group_dialog.slint` `CreateGroupDialog`): opened from the sidebar's
//! "Yeni Grup" action next to the "Messages" title. A two-step flow — select people (search +
//! multi-select from the friend directory and DM participants, with selected pills), then name the
//! group — ending in `create_group_dm`.
//!
//! Visual target is Slint (448px plain card, the two StepButtons, the per-row check chip, the
//! selected pills, step 1's centered name field); behaviour is React (the same friend/DM buckets,
//! the 10-member cap, the placeholder built from the first selected names, the create call). The
//! avatar goes through the shared image cropper (`ImageCropModal`, aspect 1) like the web dialog.
use crate::app_api::AppApi;
use crate::home::HomeView;
use crate::input::{Edited, TextInput};
use crate::rest::dm::CreateGroupDMPayload;
use crate::theme::{alpha, tw, Theme};
use crate::ui::dialog::{dialog_description, dialog_title, Dialog};
use crate::ui::icon;
use gpui::{
    div, prelude::*, px, uniform_list, AnyElement, Context, Entity, FontWeight, MouseButton, Rgba, SharedString, Window,
};

pub(crate) const MAX_MEMBERS: usize = 10;

/// Open/close + transient UI state of the create-group dialog.
pub struct CreateGroupState {
    /// 0 = select people, 1 = name / review.
    pub step: u8,
    pub search: Entity<TextInput>,
    pub name: Entity<TextInput>,
    pub query: String,
    /// The group name (not lower-cased).
    pub name_text: String,
    /// Selected user ids, in click order.
    pub selected: Vec<i64>,
    pub loading: bool,
    /// Scroll handle for the step-0 virtualized people list (thin overlay scrollbar).
    pub user_scroll: gpui::UniformListScrollHandle,
    /// Scroll handle for the step-1 selected-member review list (thin overlay scrollbar).
    pub members_scroll: gpui::ScrollHandle,
    /// The cropped avatar, its preview, and the cropper while an image is being cropped.
    pub avatar_upload: Option<std::sync::Arc<crate::rest::Upload>>,
    pub avatar_preview: Option<std::sync::Arc<gpui::RenderImage>>,
    pub crop: Option<crate::user_settings_profile_dialogs::CropState>,
}

const MAX_AVATAR_BYTES: u64 = 5 * 1024 * 1024;

/// The crop of the open dialog, if any (the shared crop dialog works on it).
pub(crate) fn crop_of(state: &mut CreateGroupState) -> Option<&mut crate::user_settings_profile_dialogs::CropState> {
    state.crop.as_mut()
}

/// Drops the crop; `true` when there was one.
pub(crate) fn close_crop(state: &mut CreateGroupState) -> bool {
    state.crop.take().is_some()
}

/// The cropped avatar arrives (`setAvatarFile(croppedFile)`).
pub(crate) fn set_cropped(
    state: &mut CreateGroupState,
    upload: std::sync::Arc<crate::rest::Upload>,
    preview: std::sync::Arc<gpui::RenderImage>,
) {
    state.avatar_upload = Some(upload);
    state.avatar_preview = Some(preview);
}

impl CreateGroupState {
    pub fn new(cx: &mut Context<HomeView>) -> Self {
        let search = cx
            .new(|cx| TextInput::new(crate::i18n::tr("groupDM.searchFriends"), false, cx).with_placeholder_alpha(1.0));
        let name = cx.new(|cx| {
            TextInput::new(crate::i18n::tr("groupDM.groupNamePlaceholder"), false, cx).with_placeholder_alpha(1.0)
        });
        cx.subscribe(&search, |this, input, _: &Edited, cx| {
            if let Some(state) = this.create_group.as_mut() {
                state.query = input.read(cx).text().to_lowercase();
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&name, |this, input, _: &Edited, cx| {
            if let Some(state) = this.create_group.as_mut() {
                state.name_text = input.read(cx).text().to_owned();
                cx.notify();
            }
        })
        .detach();
        Self {
            step: 0,
            search,
            name,
            query: String::new(),
            name_text: String::new(),
            selected: Vec::new(),
            loading: false,
            user_scroll: gpui::UniformListScrollHandle::new(),
            members_scroll: gpui::ScrollHandle::new(),
            avatar_upload: None,
            avatar_preview: None,
            crop: None,
        }
    }
}

/// One selectable person.
#[derive(Clone)]
pub(crate) struct User {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) username: String,
    pub(crate) avatar: Option<String>,
    pub(crate) is_friend: bool,
}

/// The React `getColorForId` (abs(id) % 14) → one of 14 pastel (bg 0.2 alpha, fg) pairs.
pub(crate) fn tint(id: i64) -> (Rgba, Rgba) {
    const PALETTE: [(u32, u32); 14] = [
        (0xf43f5e, 0xfb7185),
        (0xf97316, 0xfb923c),
        (0xf59e0b, 0xfbbf24),
        (0x84cc16, 0xa3e635),
        (0x10b981, 0x34d399),
        (0x14b8a6, 0x2dd4bf),
        (0x06b6d4, 0x22d3ee),
        (0x0ea5e9, 0x38bdf8),
        (0x3b82f6, 0x60a5fa),
        (0x6366f1, 0x818cf8),
        (0x8b5cf6, 0xa78bfa),
        (0xa855f7, 0xc084fc),
        (0xd946ef, 0xe879f9),
        (0xec4899, 0xf472b6),
    ];
    let (background, foreground) = PALETTE[id.unsigned_abs() as usize % PALETTE.len()];
    (alpha(gpui::rgb(background), 0.2), gpui::rgb(foreground))
}

impl HomeView {
    /// Opens the create-group dialog on step 0 and focuses the search field.
    pub(crate) fn open_create_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = CreateGroupState::new(cx);
        state.search.read(cx).focus(window);
        self.create_group = Some(state);
        cx.notify();
    }

    pub(crate) fn close_create_group(&mut self, cx: &mut Context<Self>) {
        if self.create_group.is_some() {
            self.create_group = None;
            cx.notify();
        }
    }

    /// Friends + unique non-friend DM participants (React `allUsers`), minus the current user.
    pub(crate) fn create_group_users(&self) -> Vec<User> {
        let Some(data) = self.data() else { return Vec::new() };
        let me = data.me.id;
        let friend_ids: std::collections::HashSet<i64> = data.friends.iter().map(|f| f.friend_metadata.id).collect();

        let mut users: Vec<User> = Vec::new();
        for f in &data.friends {
            let m = &f.friend_metadata;
            if m.id == me || self.known_group_bot(m.id) {
                continue;
            }
            users.push(User {
                id: m.id,
                name: if m.display_name.is_empty() {
                    m.username.clone()
                } else {
                    m.display_name.clone()
                },
                username: m.username.clone(),
                avatar: m.avatar_url.clone(),
                is_friend: true,
            });
        }
        let mut seen: std::collections::HashSet<i64> = friend_ids.clone();
        let push_participant =
            |p: &crate::app_api::DMParticipant, users: &mut Vec<User>, seen: &mut std::collections::HashSet<i64>| {
                if p.user_id == me || crate::chat::conversation_tools::bot(p) || !seen.insert(p.user_id) {
                    return;
                }
                users.push(User {
                    id: p.user_id,
                    name: if p.display_name.is_empty() {
                        p.username.clone()
                    } else {
                        p.display_name.clone()
                    },
                    username: p.username.clone(),
                    avatar: p.avatar_url.clone(),
                    is_friend: false,
                });
            };
        for dm in &data.dms {
            if !dm.is_group {
                if let Some(p) = dm.participant.as_ref() {
                    push_participant(p, &mut users, &mut seen);
                }
            } else {
                for p in &dm.participants {
                    push_participant(p, &mut users, &mut seen);
                }
            }
        }
        users
    }

    fn create_group_toggle(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(state) = self.create_group.as_mut() {
            if let Some(pos) = state.selected.iter().position(|x| *x == id) {
                state.selected.remove(pos);
            } else if state.selected.len() < MAX_MEMBERS {
                state.selected.push(id);
            }
            cx.notify();
        }
    }

    /// The placeholder group name (first three selected names, "+N" for the rest) — React `placeholderName`.
    fn create_group_placeholder(&self) -> String {
        let Some(state) = self.create_group.as_ref() else {
            return String::new();
        };
        if !state.name_text.trim().is_empty() || state.selected.is_empty() {
            return String::new();
        }
        let users = self.create_group_users();
        let names: Vec<String> = state
            .selected
            .iter()
            .take(3)
            .filter_map(|id| users.iter().find(|u| u.id == *id).map(|u| u.name.clone()))
            .collect();
        let mut out = names.join(", ");
        if state.selected.len() > 3 {
            out.push_str(&format!(" +{}", state.selected.len() - 3));
        }
        out
    }

    fn create_group_submit(&mut self, cx: &mut Context<Self>) {
        if !self.guard_moderation(crate::moderation_ui::Action::DmSend, None, cx) { return; }
        let Some(state) = self.create_group.as_ref() else {
            return;
        };
        if state.selected.is_empty() || state.loading {
            return;
        }
        let Some(session) = self.data().map(|d| d.session.clone()) else {
            return;
        };
        let recipients: Vec<String> = state.selected.iter().map(|id| id.to_string()).collect();
        let name = {
            let typed = state.name_text.trim();
            if !typed.is_empty() {
                Some(typed.to_owned())
            } else {
                let placeholder = self.create_group_placeholder();
                (!placeholder.is_empty()).then_some(placeholder)
            }
        };
        if let Some(state) = self.create_group.as_mut() {
            state.loading = true;
        }
        cx.notify();
        let payload = CreateGroupDMPayload {
            recipients,
            name,
            avatar: self.create_group.as_ref().and_then(|s| s.avatar_upload.as_ref()).map(|u| (**u).clone()),
        };
        // the picked members become the new row's participants until the gateway's `dm_created` arrives
        let users = self.create_group_users();
        let participants: Vec<crate::app_api::DMParticipant> = self
            .create_group
            .as_ref()
            .map(|s| s.selected.clone())
            .unwrap_or_default()
            .iter()
            .filter_map(|id| users.iter().find(|user| user.id == *id))
            .map(|user| crate::app_api::DMParticipant {
                user_id: user.id,
                username: user.username.clone(),
                display_name: user.name.clone(),
                avatar_url: user.avatar.clone(),
                ..Default::default()
            })
            .collect();
        let work = cx.background_spawn(async move {
            let api = AppApi::for_session(session, 0)?;
            crate::rest::dm::create_group_dm(&api, &payload)
        });
        cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(resp) => {
                        // No refetch (the list endpoint has no last message): the gateway's
                        // `dm_created` normally adds the row; the response is the fallback.
                        let channel = resp.channel_id.clone();
                        this.nav.pending_dm = Some(channel.clone());
                        this.insert_dm(
                            crate::app_api::DMChannel {
                                id: resp.id,
                                channel_id: resp.channel_id,
                                is_group: true,
                                name: Some(resp.name),
                                icon: resp.icon,
                                owner_id: resp.owner_id,
                                last_message_at: resp.last_message_at.or_else(|| Some(resp.created_at.clone())),
                                created_at: resp.created_at,
                                participants,
                                ..Default::default()
                            },
                            cx,
                        );
                        this.close_create_group(cx);
                    }
                    Err(_) => {
                        if let Some(state) = this.create_group.as_mut() {
                            state.loading = false;
                        }
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// The create-group dialog overlay: `None` when closed.
    pub(crate) fn create_group_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let step = self.create_group.as_ref()?.step;
        let this = cx.entity();

        // Header: title + description depend on the step.
        let (title_key, desc_key) = if step == 0 {
            ("groupDM.create", "groupDM.selectPeopleDesc")
        } else {
            ("groupDM.groupDetails", "groupDM.detailsDesc")
        };
        let header = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .p(px(16.0))
            .pr(px(56.0))
            .border_b_1()
            .border_color(Theme::border_subtle())
            .child(dialog_title(crate::i18n::tr(title_key), 18.0))
            .child(dialog_description(crate::i18n::tr(desc_key), 14.0));

        let body = if step == 0 {
            self.create_group_select(cx)
        } else {
            self.create_group_details(cx)
        };

        let dismiss = this.clone();
        let cropping = self.create_group.as_ref().is_some_and(|s| s.crop.is_some());
        let crop = cropping.then(|| self.crop_dialog(window, cx));
        Some(
            div().absolute().inset_0().size_full().child(
            Dialog::new("create-group")
                .plain()
                .max_width(448.0)
                .on_dismiss(move |_, cx| {
                    dismiss.update(cx, |view, cx| view.close_create_group(cx));
                })
                .child(header)
                .child(body),
            )
            .children(crop)
            .into_any_element(),
        )
    }

    /// Picks the group avatar (native file picker), checks the 5MB limit and opens the cropper.
    fn create_group_pick_avatar(&mut self, cx: &mut Context<Self>) {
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
            if std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0) > MAX_AVATAR_BYTES {
                let _ = this.update(cx, |this, cx| this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("groupDM.fileTooLarge"), "", cx));
                return;
            }
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("group-avatar.png").to_owned();
            let decoded = cx
                .background_spawn(async move { image::open(&path).map(|image| image.to_rgba8()).map_err(|error| error.to_string()) })
                .await;
            let _ = this.update(cx, |this, cx| match decoded {
                Ok(image) => {
                    if let Some(state) = this.create_group.as_mut() {
                        state.crop = Some(crate::user_settings_profile_dialogs::CropState::for_group(name, image));
                    }
                    cx.notify();
                }
                Err(_) => this.toast(crate::auth::ToastKind::Error, crate::i18n::tr("groupDM.errorOccurred"), "", cx),
            });
        })
        .detach();
    }

    /// Step 0: search field, selected pills, counter, the member list, and the cancel / continue bar.
    fn create_group_select(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        let selected = self
            .create_group
            .as_ref()
            .map(|s| s.selected.clone())
            .unwrap_or_default();
        let has_query = self.create_group.as_ref().is_some_and(|s| !s.query.is_empty());
        let query = self.create_group.as_ref().map(|s| s.query.clone()).unwrap_or_default();

        // Search field.
        let search_input = self.create_group.as_ref().map(|s| s.search.clone());
        let focus_input = search_input.clone();
        let clear_input = search_input.clone();
        let field = div().px(px(16.0)).py(px(12.0)).child(
            crate::ui::Input::new("cg-field").height(36.0).icon("icons/solar-magnifer-bold-duotone.svg")
                .when_some(focus_input, |d, input| {
                    d.on_press(move |_, window, cx| input.read(cx).focus(window))
                })
                .children(search_input).into_div().rounded(px(12.0))
                .when(has_query, |d| {
                    let this = this.clone();
                    d.child(
                        div()
                            .id("cg-clear")
                            .flex_none()
                            .cursor_pointer()
                            .child(icon("icons/lucide-x.svg", 16.0, Theme::text_muted()))
                            .when_some(clear_input, |d, input| {
                                d.on_click(move |_, _, cx| {
                                    input.update(cx, |input, cx| input.clear(cx));
                                    this.update(cx, |view, cx| {
                                        if let Some(state) = view.create_group.as_mut() {
                                            state.query.clear();
                                        }
                                        cx.notify();
                                    });
                                })
                            }),
                    )
                }),
        );

        // Selected pills (wrap).
        let users = self.create_group_users();
        let pills = (!selected.is_empty()).then(|| {
            let mut wrap = div().px(px(16.0)).pb(px(12.0)).flex().flex_wrap().gap(px(6.0));
            for id in &selected {
                let Some(user) = users.iter().find(|u| u.id == *id) else {
                    continue;
                };
                let uid = *id;
                let face = self.avatar(user.avatar.as_deref(), &user.name, 20.0, 10.0, cx);
                let face = crate::profile_effects::avatar(user.id, 20., face, false);
                wrap = wrap.child(
                    div()
                        .id(SharedString::from(format!("cg-pill-{id}")))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .pl(px(4.0))
                        .pr(px(8.0))
                        .py(px(3.0))
                        .rounded_full()
                        .border_1()
                        .border_color(alpha(Theme::accent_primary(), 0.3))
                        .bg(Theme::accent_subtle())
                        .cursor_pointer()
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
                                .text_color(Theme::accent_primary_text())
                                .child(SharedString::from(user.name.clone())),
                        )
                        .child(icon(
                            "icons/lucide-x.svg",
                            12.0,
                            alpha(Theme::accent_primary_text(), 0.6),
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| this.create_group_toggle(uid, cx))),
                );
            }
            wrap
        });

        // Counter.
        let counter =
            div()
                .px(px(16.0))
                .pb(px(8.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(Theme::text_muted())
                        .child(SharedString::from(crate::i18n::format(
                            "groupDM.selectedCount",
                            &[
                                ("current", &selected.len().to_string()),
                                ("max", &MAX_MEMBERS.to_string()),
                            ],
                        ))),
                );

        // Member list (filtered by query), max 300px.
        let filtered: Vec<&User> = users
            .iter()
            .filter(|u| {
                query.is_empty() || u.name.to_lowercase().contains(&query) || u.username.to_lowercase().contains(&query)
            })
            .collect();
        let list: AnyElement = if filtered.is_empty() {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .py(px(48.0))
                .px(px(16.0))
                .child(
                    div()
                        .size(px(48.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(alpha(Theme::surface_inset(), 0.4))
                        .child(icon("icons/solar-ghost-bold-duotone.svg", 24.0, Theme::text_muted())),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(Theme::text_tertiary())
                        .child(SharedString::from(crate::i18n::tr("groupDM.noPersonFound"))),
                )
                .into_any_element()
        } else {
            // Virtualized member list: each row is a fixed 52px, so uniform_list measures row 0 and
            // lays the rest out from it, mounting only the viewport's rows. The filtered users are
            // moved into the 'static processor; checked / disabled are recomputed per paint from the
            // live selection so scroll mount/unmount keeps the check chips correct, and the item
            // count follows the query because `create_group_select` rebuilds the list on each edit.
            let rows: Vec<User> = filtered.into_iter().cloned().collect();
            let scroll_handle = self
                .create_group
                .as_ref()
                .map(|s| s.user_scroll.clone())
                .unwrap_or_default();
            let list = uniform_list(
                "cg-user-list",
                rows.len(),
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    let selected = this
                        .create_group
                        .as_ref()
                        .map(|s| s.selected.clone())
                        .unwrap_or_default();
                    range
                        .map(|i| {
                            let user = &rows[i];
                            let checked = selected.contains(&user.id);
                            let disabled = !checked && selected.len() >= MAX_MEMBERS;
                            this.create_group_user_row(user, checked, disabled, cx)
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(scroll_handle.clone())
            .size_full();
            // Fixed-height scroll area: the `Auto`-sized list virtualizes and scrolls inside this
            // definite 300px box; the dialog sizes itself to header + search + this box. A thin
            // overlay scrollbar sits over it, drawn only when the rows overflow.
            div()
                .relative()
                .h(px(300.0))
                .overflow_hidden()
                .px(px(8.0))
                .child(list)
                .child(crate::ui::scrollbar(
                    "cg-user-scrollbar",
                    crate::ui::ScrollMetrics::from_uniform(&scroll_handle),
                    crate::ui::ScrollTarget::Uniform(scroll_handle.clone()),
                ))
                .into_any_element()
        };

        let can_continue = !selected.is_empty();
        let footer = div()
            .flex()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .child(step_button(
                "cg-cancel",
                crate::i18n::tr("groupDM.cancel"),
                false,
                false,
                false,
                None,
                cx.listener(|this, _, _, cx| this.close_create_group(cx)),
            ))
            .child(step_button(
                "cg-continue",
                crate::i18n::tr("groupDM.continue"),
                true,
                !can_continue,
                false,
                Some("icons/lucide-arrow-right.svg"),
                cx.listener(|this, _, _, cx| {
                    if this.create_group.as_ref().is_some_and(|s| !s.selected.is_empty()) {
                        if let Some(state) = this.create_group.as_mut() {
                            state.step = 1;
                        }
                        cx.notify();
                    }
                }),
            ));

        div()
            .flex()
            .flex_col()
            .child(field)
            .children(pills)
            .child(counter)
            .child(list)
            .child(footer)
            .into_any_element()
    }

    /// One member row: avatar in a ring, name (+ "DM" tag for a non-friend), @username, and the check
    /// chip on the right.
    fn create_group_user_row(
        &mut self,
        user: &User,
        checked: bool,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (tint_bg, tint_fg) = tint(user.id);
        let id = user.id;
        let face = self.avatar(user.avatar.as_deref(), &user.name, 36.0, 14.0, cx);
        let face = crate::profile_effects::avatar(user.id, 36., face, false);
        let group_name = SharedString::from(format!("cg-row-{id}"));
        div()
            .id(SharedString::from(format!("cg-row-click-{id}")))
            .group(group_name.clone())
            .h(px(52.0))
            .w_full()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(12.0))
            .rounded(px(12.0))
            .when(disabled, |d| d.opacity(0.4))
            .when(!disabled, |d| {
                d.cursor_pointer().hover(|s| s.bg(Theme::interactive_muted()))
            })
            .child(
                div()
                    .size(px(40.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_2()
                    .border_color(Theme::border_default())
                    .child(div().size(px(36.0)).overflow_hidden().rounded_full().child(face)),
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
                                    // React Tailwind `text-sm` leading (14/20): keep name+@username tight.
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(user.name.clone())),
                            )
                            .when(!user.is_friend, |d| {
                                d.child(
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
            .child(
                div()
                    .size(px(24.0))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(tint_bg)
                    .when(!checked, |d| {
                        d.opacity(0.0).group_hover(group_name.clone(), |s| s.opacity(1.0))
                    })
                    .when(checked, |d| d.opacity(1.0))
                    .child(icon("icons/lucide-check.svg", 14.0, tint_fg)),
            )
            .when(!disabled, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| this.create_group_toggle(id, cx)))
            })
            .into_any_element()
    }

    /// Step 1: the centered group-name field + hint, the selected-members list, and the back / create bar.
    fn create_group_details(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self
            .create_group
            .as_ref()
            .map(|s| s.selected.clone())
            .unwrap_or_default();
        let loading = self.create_group.as_ref().is_some_and(|s| s.loading);
        let placeholder = self.create_group_placeholder();
        let name_input = self.create_group.as_ref().map(|s| s.name.clone());
        let focus_name = name_input.clone();
        let name_empty = self
            .create_group
            .as_ref()
            .is_some_and(|s| s.name_text.trim().is_empty());

        // Name field (centered), with the "optional" label above and the hint below.
        let placeholder_text = if placeholder.is_empty() {
            crate::i18n::tr("groupDM.groupNamePlaceholder").to_owned()
        } else {
            placeholder
        };
        let avatar_preview = self.create_group.as_ref().and_then(|s| s.avatar_preview.clone());
        let has_avatar = avatar_preview.is_some();
        let mut avatar_tile = div()
            .id("cg-avatar")
            .group("cg-avatar")
            .relative()
            .size(px(96.0))
            .mb(px(16.0))
            .rounded(px(16.0))
            .overflow_hidden()
            .bg(Theme::surface_overlay())
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.create_group_pick_avatar(cx)));
        avatar_tile = match avatar_preview {
            Some(image) => avatar_tile
                .child(gpui::img(image).size_full().rounded(px(16.0)).object_fit(gpui::ObjectFit::Cover))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(alpha(tw::black(), 0.5))
                        .opacity(0.0)
                        .group_hover("cg-avatar", |style| style.opacity(1.0))
                        .child(icon("icons/solar-camera-bold-duotone.svg", 24.0, Theme::text_primary())),
                ),
            None => avatar_tile.child(icon("icons/solar-gallery-bold-duotone.svg", 40.0, Theme::text_muted())),
        };
        let mut avatar_frame = div().relative().child(avatar_tile);
        if has_avatar {
            avatar_frame = avatar_frame.child(
                div()
                    .id("cg-avatar-remove")
                    .absolute()
                    .top(px(6.0))
                    .right(px(6.0))
                    .size(px(24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(alpha(Theme::surface_raised(), 0.8))
                    .hover(|style| style.bg(Theme::surface_raised()))
                    .cursor_pointer()
                    .child(icon("icons/lucide-x.svg", 14.0, Theme::text_secondary()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(state) = this.create_group.as_mut() {
                            state.avatar_upload = None;
                            state.avatar_preview = None;
                        }
                        cx.notify();
                    })),
            );
        }
        let name_block = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .px(px(16.0))
            .py(px(24.0))
            .child(avatar_frame)
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(crate::i18n::tr("groupDM.groupNameOptional"))),
            )
            .child(
                div()
                    .id("cg-name-field")
                    .w(px(320.0))
                    .max_w_full()
                    .h(px(44.0))
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(16.0))
                    .rounded(px(12.0))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .bg(alpha(Theme::surface_inset(), 0.4))
                    .when_some(focus_name, |d, input| {
                        d.on_mouse_down(MouseButton::Left, move |_, window, cx| input.read(cx).focus(window))
                    })
                    .when(name_empty, |d| {
                        d.child(
                            div()
                                .absolute()
                                .text_size(px(14.0))
                                .text_color(Theme::text_muted())
                                .child(SharedString::from(placeholder_text)),
                        )
                    })
                    .children(name_input.map(|input| div().w_full().child(input))),
            )
            .child(
                div()
                    .w(px(320.0))
                    .max_w_full()
                    .text_size(px(11.0))
                    .text_color(Theme::text_muted())
                    .text_center()
                    .child(SharedString::from(crate::i18n::tr("groupDM.groupNameHint"))),
            );

        // Selected-members list.
        let users = self.create_group_users();
        let members_title = div()
            .px(px(16.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(Theme::text_muted())
                    .child(SharedString::from(crate::i18n::format(
                        "groupDM.selectedMembers",
                        &[("count", &selected.len().to_string())],
                    ))),
            );
        let mut member_rows = div()
            .mx(px(16.0))
            .mt(px(8.0))
            .rounded(px(12.0))
            .border_1()
            .border_color(Theme::border_subtle())
            .bg(alpha(Theme::surface_inset(), 0.4))
            .overflow_hidden();
        let count = selected.len();
        for (index, id) in selected.iter().enumerate() {
            let Some(user) = users.iter().find(|u| u.id == *id) else {
                continue;
            };
            let face = self.avatar(user.avatar.as_deref(), &user.name, 32.0, 12.0, cx);
            let face = crate::profile_effects::avatar(user.id, 32., face, false);
            member_rows = member_rows.child(
                div()
                    .h(px(53.0))
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .when(index + 1 != count, |d| {
                        d.border_b_1().border_color(Theme::border_subtle())
                    })
                    .child(
                        div()
                            .size(px(32.0))
                            .flex_none()
                            .overflow_hidden()
                            .rounded_full()
                            .child(face),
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
                                    // React `text-sm` leading (14/20): keep name+@username tight.
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::MEDIUM))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(user.name.clone())),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(format!("@{}", user.username))),
                            ),
                    ),
            );
        }
        let members_scroll = self
            .create_group
            .as_ref()
            .map(|s| s.members_scroll.clone())
            .unwrap_or_default();
        let members = div()
            .relative()
            .max_h(px(212.0))
            .child(
                div()
                    .id("cg-members")
                    .max_h(px(212.0))
                    .overflow_y_scroll()
                    .track_scroll(&members_scroll)
                    .child(member_rows),
            )
            .child(crate::ui::scrollbar::div_scrollbar("cg-members-scrollbar", &members_scroll));

        let footer = div()
            .flex()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(12.0))
            .mt(px(8.0))
            .border_t_1()
            .border_color(Theme::border_subtle())
            .child(step_button(
                "cg-back",
                crate::i18n::tr("groupDM.back"),
                false,
                false,
                false,
                Some("icons/lucide-arrow-left.svg"),
                cx.listener(|this, _, _, cx| {
                    if let Some(state) = this.create_group.as_mut() {
                        state.step = 0;
                    }
                    cx.notify();
                }),
            ))
            .child(step_button(
                "cg-create",
                crate::i18n::tr(if loading { "groupDM.creating" } else { "groupDM.create" }),
                true,
                false,
                loading,
                Some("icons/solar-users-group-rounded-bold-duotone.svg"),
                cx.listener(|this, _, _, cx| this.create_group_submit(cx)),
            ));

        div()
            .flex()
            .flex_col()
            .child(name_block)
            .child(members_title)
            .child(members)
            .child(footer)
            .into_any_element()
    }
}

/// A StepButton (Slint `StepButton`): primary stretches and is accent-filled, secondary is a plain
/// surface-inset pill. `busy` shows a spinner, `icon` an optional glyph.
#[allow(clippy::too_many_arguments)]
fn step_button(
    id: &'static str,
    text: impl Into<SharedString>,
    primary: bool,
    disabled: bool,
    busy: bool,
    svg: Option<&'static str>,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let text: SharedString = text.into();
    if primary {
        let reason = match id {
            "cg-continue" => crate::i18n::tr("groupDM.selectPeopleDesc"),
            "cs-join-btn" => crate::i18n::tr("server.joinModal.inviteLink"),
            "cs-template-btn" => crate::i18n::tr("server.createModal.serverNameRequired"),
            _ => crate::i18n::tr("server.createModal.serverNameRequired"),
        };
        div().flex_1().min_w_0().child(crate::ui::Btn::new(id, text).height(40.0)
            .disabled(disabled).loading(busy).disabled_reason(reason.to_owned())
            .when_some(svg, |button, svg| button.icon(svg)).on_click(on_click)).into_any_element()
    } else {
        crate::ui::Button::new(id, text).variant(crate::ui::ButtonVariant::Outline)
            .size(crate::ui::ButtonSize::Lg).disabled(disabled || busy)
            .when_some(svg, |button, svg| button.icon(svg)).on_click(on_click).into_any_element()
    }
}
