//! Step 3 of `OnboardingEditor.tsx` (the server guide), `TaskDialog.tsx`, `ResourceDialog.tsx`, `WelcomeDialog.tsx`
//! and `ImageUpload.tsx`.
use super::assets::Asset;
use super::chrome::*;
use super::*;
use crate::i18n::{format as t_format, tr};
use crate::theme::tw;
use crate::ui::Dialog;

pub(super) struct TaskDraft {
    pub existing: bool,
    pub task: OnboardingTask,
    pub title: Entity<TextInput>,
}

pub(super) struct ResourceDraft {
    /// The channel the resource had when the dialog opened (`None` when adding).
    pub previous: Option<String>,
    pub resource: OnboardingResource,
    pub title: Entity<TextInput>,
    pub description: Entity<TextInput>,
}

pub(super) struct WelcomeDraft {
    pub author: String,
    pub text: Entity<TextInput>,
}

fn field(placeholder: &str, max: usize, multiline: bool, cx: &mut Context<HomeView>) -> Entity<TextInput> {
    let placeholder = placeholder.to_owned();
    cx.new(|cx| {
        let mut input = TextInput::new(placeholder, false, cx).with_max_len(max).with_text_size(if multiline { 13.0 } else { 14.0 });
        if multiline {
            input = input.with_multiline();
        }
        input
    })
}

impl HomeView {
    // ---- the step ----

    pub(super) fn orientation_guide(&mut self, c: &OnboardingConfig, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.ss_orientation_saving();
        let channels = self.ss_orientation_channels();
        let o = self.server_settings.as_ref().unwrap().orientation.as_ref().unwrap();
        let authors = o.authors.clone();
        let mut panel = setup_panel().child(setup_block(true, true).child(self.orientation_toggle_row(
            "ss-guide-enabled",
            tr("orientation.enableGuide"),
            Some(tr("orientation.enableGuideDescription")),
            c.guide.enabled,
            |c, v| c.guide.enabled = v,
            cx,
        )));
        if !c.guide.enabled {
            return panel.into_any_element();
        }
        // banner
        panel = panel.child(setup_block(false, false).child(self.orientation_image_upload(
            "ss-guide-banner",
            tr("orientation.guideBanner").to_owned(),
            c.guide.banner_url.clone(),
            Asset::Banner,
            true,
            cx,
        )));
        // welcome sign
        let author_name = authors
            .iter()
            .find(|a| a.0 == c.guide.welcome_author_id)
            .map(|a| a.1.clone())
            .or_else(|| (c.guide.welcome_author_id == self.data().map(|d| d.me.id.to_string()).unwrap_or_default()).then(|| self.data().map(|d| d.me.display_name.clone().unwrap_or_else(|| d.me.username.clone())).unwrap_or_default()))
            .unwrap_or_else(|| tr("orientation.welcomeAuthor").to_owned());
        let has_welcome = !c.guide.welcome.is_empty();
        panel = panel.child(
            setup_block(false, false)
                .child(
                    heading_row()
                        .child(block_heading(tr("orientation.welcomeSign"), Some(tr("orientation.welcomeSignDesc"))))
                        .child(
                            secondary_button(
                                "ss-guide-welcome-edit",
                                Some(if has_welcome { "icons/solar-pen-bold-duotone.svg" } else { "icons/solar-add-circle-bold-duotone.svg" }),
                                tr(if has_welcome { "common.edit" } else { "orientation.createWelcome" }),
                                busy,
                            )
                            .on_click(cx.listener(|this, _, window, cx| this.ss_welcome_open(window, cx))),
                        ),
                )
                .when(has_welcome, |d| {
                    d.child(
                        div()
                            .mt(px(14.0))
                            .px(px(16.0))
                            .py(px(14.0))
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(Theme::border_default())
                            .bg(Theme::surface_overlay())
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_secondary())
                                    .child(SharedString::from(author_name)),
                            )
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .text_size(px(13.0))
                                    .line_height(px(21.0))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(c.guide.welcome.clone())),
                            ),
                    )
                }),
        );
        // tasks
        let mut task_rows = stack(10.0);
        for task in &c.guide.tasks {
            let target = channels.iter().find(|ch| ch.0 == task.channel_id);
            let (edit_task, remove_id) = (task.clone(), task.id.clone());
            let sub = format!(
                "{} · {}",
                target.map(|t| format!("# {}", t.1)).unwrap_or_else(|| tr("orientation.taskDestination").to_owned()),
                tr(if task.completion == Some(OnboardingTaskCompletion::Message) { "orientation.taskDoneMessage" } else { "orientation.taskDoneVisit" })
            );
            task_rows = task_rows.child(
                row(SharedString::from(format!("ss-guide-task-{}", task.id)))
                    .child(match task.icon_url.clone().filter(|u| !u.is_empty()).and_then(|url| self.remote_picture(&url, 88, Some(44.0), 10.0, cx)) {
                        Some(picture) => picture,
                        None => row_icon("icons/solar-flag-bold-duotone.svg").into_any_element(),
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(if task.title.is_empty() { tr("orientation.taskTitle").to_owned() } else { task.title.clone() })),
                            )
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .truncate()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(sub)),
                            ),
                    )
                    .child(
                        edit_button(SharedString::from(format!("ss-guide-task-edit-{}", task.id)), tr("common.edit"), Some("icons/solar-pen-bold-duotone.svg"))
                            .on_click(cx.listener(move |this, _, window, cx| this.ss_task_open(Some(edit_task.clone()), window, cx))),
                    )
                    .child(trash_button(SharedString::from(format!("ss-guide-task-remove-{}", task.id))).on_click(cx.listener(move |this, _, _, cx| {
                        let id = remove_id.clone();
                        this.ss_orientation_change(move |c| c.guide.tasks.retain(|t| t.id != id), cx)
                    }))),
            );
        }
        let tasks_full = busy || c.guide.tasks.len() >= 5;
        panel = panel.child(
            setup_block(false, false)
                .child(
                    div().mb(px(12.0)).child(
                        heading_row()
                            .child(block_heading(tr("orientation.tasks"), Some(tr("orientation.tasksHint"))))
                            .child(count_chip(format!("{}/5", c.guide.tasks.len()))),
                    ),
                )
                .child(mode_note("icons/solar-info-circle-bold-duotone.svg", format!("{} {}", tr("orientation.tasksInfoDesc"), tr("orientation.tasksBehavior")), true).mt(px(0.0)).mb(px(12.0)))
                .child(
                    stack(12.0).child(task_rows).child({
                        let button = add_button("ss-guide-add-task", tr("orientation.addTask"), tasks_full);
                        if tasks_full {
                            button
                        } else {
                            button.on_click(cx.listener(|this, _, window, cx| this.ss_task_open(None, window, cx)))
                        }
                    }),
                ),
        );
        // resources
        let mut resource_rows = stack(10.0);
        for id in &c.guide.resource_channel_ids {
            let resource = c
                .guide
                .resources
                .iter()
                .find(|r| &r.channel_id == id)
                .cloned()
                .unwrap_or_else(|| OnboardingResource { channel_id: id.clone(), ..Default::default() });
            let target = channels.iter().find(|ch| &ch.0 == id);
            let title = if !resource.title.is_empty() {
                resource.title.clone()
            } else {
                target.map(|t| t.1.clone()).unwrap_or_else(|| t_format("orientation.unavailableOption", &[("id", id)]))
            };
            let sub = format!(
                "{}{}",
                target.map(|t| format!("# {}", t.1)).unwrap_or_default(),
                if resource.description.is_empty() { String::new() } else { format!(" · {}", resource.description) }
            );
            let (edit_resource, remove_id) = (resource.clone(), id.clone());
            resource_rows = resource_rows.child(
                row(SharedString::from(format!("ss-guide-resource-{id}")))
                    .child(match resource.icon_url.clone().filter(|u| !u.is_empty()).and_then(|url| self.remote_picture(&url, 88, Some(44.0), 10.0, cx)) {
                        Some(picture) => picture,
                        None => row_icon("icons/solar-book-bookmark-bold-duotone.svg").into_any_element(),
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.0))
                                    .line_height(px(20.0))
                                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                    .text_color(Theme::text_primary())
                                    .child(SharedString::from(title)),
                            )
                            .child(
                                div()
                                    .mt(px(4.0))
                                    .truncate()
                                    .text_size(px(12.0))
                                    .line_height(px(16.0))
                                    .text_color(Theme::text_muted())
                                    .child(SharedString::from(sub)),
                            ),
                    )
                    .child(
                        edit_button(SharedString::from(format!("ss-guide-resource-edit-{id}")), tr("common.edit"), Some("icons/solar-pen-bold-duotone.svg"))
                            .on_click(cx.listener(move |this, _, window, cx| this.ss_resource_open(Some(edit_resource.clone()), window, cx))),
                    )
                    .child(trash_button(SharedString::from(format!("ss-guide-resource-remove-{id}"))).on_click(cx.listener(move |this, _, _, cx| {
                        let id = remove_id.clone();
                        this.ss_orientation_change(
                            move |c| {
                                c.guide.resource_channel_ids.retain(|i| i != &id);
                                c.guide.resources.retain(|r| r.channel_id != id);
                            },
                            cx,
                        )
                    }))),
            );
        }
        let resources_full = busy || c.guide.resource_channel_ids.len() >= 20;
        panel = panel.child(
            setup_block(false, false)
                .child(
                    div().mb(px(12.0)).child(
                        heading_row()
                            .child(block_heading(tr("orientation.resources"), Some(tr("orientation.resourcesHint"))))
                            .child(count_chip(t_format("orientation.resourcesSelected", &[("count", &c.guide.resource_channel_ids.len().to_string())]))),
                    ),
                )
                .child(mode_note("icons/solar-info-circle-bold-duotone.svg", format!("{} {}", tr("orientation.resourcesInfoDesc"), tr("orientation.resourcesBehavior")), true).mt(px(0.0)).mb(px(12.0)))
                .child(
                    stack(12.0).child(resource_rows).child({
                        let button = add_button("ss-guide-add-resource", tr("orientation.addResource"), resources_full);
                        if resources_full {
                            button
                        } else {
                            button.on_click(cx.listener(|this, _, window, cx| this.ss_resource_open(None, window, cx)))
                        }
                    }),
                ),
        );
        panel.into_any_element()
    }

    // ---- ImageUpload ----

    pub(super) fn orientation_image_upload(&mut self, key: &str, title: String, value: Option<String>, target: Asset, banner: bool, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.ss_orientation_saving();
        let value = value.filter(|v| !v.is_empty());
        let pick = target.clone();
        let remove = target.clone();
        let slot = div()
            .id(SharedString::from(format!("{key}-slot")))
            .when(banner, |d| d.w_full().h(px(220.0)))
            .when(!banner, |d| d.size(px(72.0)).flex_none())
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(px(12.0))
            .bg(Theme::surface_inset())
            .text_color(Theme::text_tertiary())
            .when(banner, |d| d.border_1().border_dashed().border_color(Theme::border_strong()))
            .when(!banner, |d| d.border_1().border_color(Theme::border_default()))
            .when(busy, |d| d.opacity(0.6).cursor_not_allowed())
            .when(!busy, |d| {
                d.cursor_pointer()
                    .hover(|s| if banner { s.border_color(Theme::accent_primary()) } else { s.border_color(Theme::border_strong()) })
                    .on_click(cx.listener(move |this, _, _, cx| this.ss_orientation_pick(pick.clone(), cx)))
            })
            .child(if busy {
                crate::ui::spinner(SharedString::from(format!("{key}-busy")), 20.0, Theme::text_muted()).into_any_element()
            } else if let Some(picture) = value.clone().and_then(|url| self.remote_picture(&url, 288, None, 0.0, cx)) {
                picture
            } else {
                icon("icons/solar-gallery-add-bold-duotone.svg", 24.0, Theme::text_tertiary()).into_any_element()
            });
        let info = div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(13.0))
                    .line_height(px(18.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(Theme::text_primary())
                    .child(SharedString::from(title)),
            )
            .child(
                div()
                    .mt(px(4.0))
                    .text_size(px(11.0))
                    .line_height(px(18.0))
                    .text_color(Theme::text_muted())
                    .child(tr(if banner { "orientation.guideBannerHint" } else { "orientation.imageHint" })),
            )
            .when(value.is_some(), |d| {
                d.child(
                    div()
                        .id(SharedString::from(format!("{key}-remove")))
                        .mt(px(6.0))
                        .text_size(px(13.0))
                        .font(crate::theme::inter(FontWeight::SEMIBOLD))
                        .text_color(RED)
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.8))
                        .on_click(cx.listener(move |this, _, _, cx| this.ss_orientation_set_asset(&remove, String::new(), cx)))
                        .child(tr("orientation.removeImage")),
                )
            });
        if banner {
            div().w_full().flex().flex_col().gap(px(14.0)).child(info).child(slot).into_any_element()
        } else {
            div().w_full().flex().items_start().justify_between().gap(px(16.0)).child(info).child(slot).into_any_element()
        }
    }

    // ---- shared dialog frame ----

    #[allow(clippy::too_many_arguments)]
    fn orientation_dialog(
        &self,
        id: &'static str,
        title: &str,
        body: AnyElement,
        remove: Option<Box<dyn Fn(&mut HomeView, &mut Context<HomeView>)>>,
        valid: bool,
        save: Box<dyn Fn(&mut HomeView, &mut Context<HomeView>)>,
        close: Box<dyn Fn(&mut HomeView, &mut Context<HomeView>)>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = cx.entity().downgrade();
        let close = std::rc::Rc::new(close);
        let (close_a, close_b) = (close.clone(), close.clone());
        let footer = div()
            .px(px(20.0))
            .py(px(16.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .border_t_1()
            .border_color(Theme::border_default())
            .bg(Theme::surface_overlay())
            .child(div().children(remove.map(|remove| {
                div()
                    .id(SharedString::from(format!("{id}-remove")))
                    .text_size(px(13.0))
                    .font(crate::theme::inter(FontWeight::SEMIBOLD))
                    .text_color(RED)
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.8))
                    .on_click(cx.listener(move |this, _, _, cx| remove(this, cx)))
                    .child(tr("orientation.removeAnswer"))
            })))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-cancel")))
                            .min_h(px(40.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .rounded(px(12.0))
                            .border_1()
                            .border_color(Theme::border_default())
                            .text_size(px(14.0))
                            .text_color(Theme::text_secondary())
                            .cursor_pointer()
                            .hover(|s| s.bg(Theme::surface_overlay()).text_color(Theme::text_primary()))
                            .on_click(cx.listener(move |this, _, _, cx| close_a(this, cx)))
                            .child(tr("common.cancel")),
                    )
                    .child({
                        let button = primary_button(SharedString::from(format!("{id}-save")), tr("common.save"), None, None, !valid);
                        if valid {
                            button.on_click(cx.listener(move |this, _, _, cx| save(this, cx)))
                        } else {
                            button
                        }
                    }),
            );
        Dialog::new(id)
            .priority(230)
            .max_width(512.0)
            .show_close(false)
            .on_dismiss(move |_, cx| {
                let close = close_b.clone();
                let _ = view.update(cx, |this, cx| close(this, cx));
            })
            .child(
                div()
                    .child(
                        div().p(px(20.0)).bg(mix(gpui::rgb(0xa5afd0), Theme::surface_raised(), 0.14)).child(
                            div()
                                .pr(px(24.0))
                                .text_size(px(21.0))
                                .line_height(px(28.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(SharedString::from(title.to_owned())),
                        ),
                    )
                    .child(div().id(SharedString::from(format!("{id}-body"))).max_h(px(520.0)).overflow_y_scroll().p(px(20.0)).child(body))
                    .child(footer),
            )
            .into_any_element()
    }

    fn dialog_label(text: &str, required: bool) -> gpui::Div {
        div()
            .flex()
            .gap(px(4.0))
            .text_size(px(13.0))
            .line_height(px(18.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .text_color(Theme::text_primary())
            .child(SharedString::from(text.to_owned()))
            .when(required, |d| d.child(div().text_color(tw::red_400()).child("*")))
    }

    fn dialog_rule() -> gpui::Div {
        div().h(px(1.0)).w_full().bg(Theme::border_default())
    }

    fn dialog_note(key: &'static str) -> gpui::Div {
        div().text_size(px(11.0)).line_height(px(16.0)).text_color(Theme::text_muted()).child(tr(key))
    }

    fn orientation_channel_dropdown(&self, id: &'static str, value: &str, items: Vec<(String, String)>, change: impl Fn(&mut HomeView, String, &mut Context<HomeView>) + 'static, cx: &mut Context<Self>) -> AnyElement {
        let mut select = Select::new(id, (!value.is_empty()).then(|| SharedString::from(value.to_owned())))
            .placeholder(tr("orientation.selectPlaceholder"))
            .full_width();
        if !value.is_empty() && !items.iter().any(|i| i.0 == value) {
            select = select.option(value.to_owned(), t_format("orientation.unavailableOption", &[("id", value)]));
        }
        for (id, name) in items {
            select = select.option(id, format!("# {name}"));
        }
        select
            .on_change(cx.listener(move |this, value: &SharedString, _, cx| {
                change(this, value.to_string(), cx);
                cx.notify();
            }))
            .into_any_element()
    }

    // ---- TaskDialog ----

    fn ss_task_open(&mut self, task: Option<OnboardingTask>, window: &mut Window, cx: &mut Context<Self>) {
        let existing = task.is_some();
        let task = task
            .map(|mut t| {
                t.completion = t.completion.or(Some(OnboardingTaskCompletion::Visit));
                t
            })
            .unwrap_or_else(|| OnboardingTask { id: new_id(), completion: Some(OnboardingTaskCompletion::Visit), ..Default::default() });
        let title = field(tr("orientation.taskTitleExample"), 100, false, cx);
        title.update(cx, |i, cx| i.set_text(&task.title, cx));
        cx.subscribe(&title, |this, input, _: &Edited, cx| {
            let text = input.read(cx).text().to_owned();
            if let Some(d) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()).and_then(|o| o.task_dialog.as_mut()) {
                d.task.title = text;
            }
            cx.notify();
        })
        .detach();
        title.read(cx).focus(window);
        if let Some(o) = self.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
            o.task_dialog = Some(TaskDraft { existing, task, title });
            cx.notify();
        }
    }

    fn orientation_task_channels(&self) -> Vec<(String, String)> {
        let blocks = self.server_settings.as_ref().and_then(|s| s.orientation.as_ref()).and_then(|o| o.blocks.clone());
        self.ss_orientation_channels()
            .into_iter()
            .filter(|c| !blocks.as_ref().is_some_and(|b| matches!(b.get(&c.0).map(String::as_str), Some("view" | "unknown"))))
            .map(|c| (c.0, c.1))
            .collect()
    }

    pub(crate) fn ss_task_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.server_settings.as_ref()?.orientation.as_ref()?.task_dialog.as_ref()?;
        let (existing, task, title_input) = (d.existing, d.task.clone(), d.title.clone());
        let channels = self.orientation_task_channels();
        let valid = !task.title.trim().is_empty() && channels.iter().any(|c| c.0 == task.channel_id);
        let completion = task.completion.clone().unwrap_or(OnboardingTaskCompletion::Visit);
        let mut radios = div().flex().flex_col().gap(px(12.0)).child(Self::dialog_label(tr("orientation.taskDoneWhen"), true));
        for (kind, key) in [(OnboardingTaskCompletion::Visit, "orientation.taskDoneVisit"), (OnboardingTaskCompletion::Message, "orientation.taskDoneMessage")] {
            let active = completion == kind;
            let value = kind.clone();
            radios = radios.child(
                div()
                    .id(SharedString::from(format!("ss-task-completion-{key}")))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .text_size(px(14.0))
                    .text_color(Theme::text_primary())
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(d) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()).and_then(|o| o.task_dialog.as_mut()) {
                            d.task.completion = Some(value.clone());
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .size(px(18.0))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_2()
                            .border_color(if active { Theme::accent_primary() } else { Theme::border_strong() })
                            .children(active.then(|| div().size(px(8.0)).rounded_full().bg(Theme::accent_primary()))),
                    )
                    .child(tr(key)),
            );
        }
        let body = div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(Self::dialog_label(tr("orientation.taskWhat"), true))
                    .child(crate::ui::Field::new("ss-task-title", &title_input).box_height(44.0)),
            )
            .child(Self::dialog_rule())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(Self::dialog_label(tr("orientation.taskWhere"), true))
                    .child(self.orientation_channel_dropdown(
                        "ss-task-channel",
                        &task.channel_id,
                        channels,
                        |this, value, _| {
                            if let Some(d) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()).and_then(|o| o.task_dialog.as_mut()) {
                                d.task.channel_id = value;
                            }
                        },
                        cx,
                    ))
                    .child(Self::dialog_note("orientation.taskWhereNote")),
            )
            .child(Self::dialog_rule())
            .child(self.orientation_image_upload("ss-task-image", tr("orientation.imageTitle").to_owned(), task.icon_url.clone(), Asset::TaskDraft, false, cx))
            .child(Self::dialog_rule())
            .child(radios)
            .into_any_element();
        Some(self.orientation_dialog(
            "ss-task-dialog",
            tr(if existing { "orientation.editTask" } else { "orientation.addTask" }),
            body,
            existing.then(|| {
                Box::new(|this: &mut HomeView, cx: &mut Context<HomeView>| {
                    let id = this.server_settings.as_ref().and_then(|s| s.orientation.as_ref()).and_then(|o| o.task_dialog.as_ref()).map(|d| d.task.id.clone()).unwrap_or_default();
                    this.ss_orientation_change(move |c| c.guide.tasks.retain(|t| t.id != id), cx);
                    this.ss_task_close(cx);
                }) as Box<dyn Fn(&mut HomeView, &mut Context<HomeView>)>
            }),
            valid,
            Box::new(|this, cx| {
                let Some(d) = this.server_settings.as_ref().and_then(|s| s.orientation.as_ref()).and_then(|o| o.task_dialog.as_ref()) else { return };
                let (existing, mut task) = (d.existing, d.task.clone());
                task.title = task.title.trim().to_owned();
                this.ss_orientation_change(
                    move |c| {
                        if existing {
                            if let Some(slot) = c.guide.tasks.iter_mut().find(|t| t.id == task.id) {
                                *slot = task;
                            }
                        } else if c.guide.tasks.len() < 5 {
                            c.guide.tasks.push(task);
                        }
                    },
                    cx,
                );
                this.ss_task_close(cx);
            }),
            Box::new(|this, cx| {
                this.ss_task_close(cx);
            }),
            cx,
        ))
    }

    pub(crate) fn ss_task_close(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(o) = self.server_settings.as_mut().and_then(|s| s.orientation.as_mut()).filter(|o| o.task_dialog.is_some()) else { return false };
        o.task_dialog = None;
        cx.notify();
        true
    }

    // ---- ResourceDialog ----

    fn ss_resource_open(&mut self, resource: Option<OnboardingResource>, window: &mut Window, cx: &mut Context<Self>) {
        let previous = resource.as_ref().map(|r| r.channel_id.clone());
        let resource = resource.unwrap_or_default();
        let title = field("", 100, false, cx);
        title.update(cx, |i, cx| i.set_text(&resource.title, cx));
        let description = field("", 200, true, cx);
        description.update(cx, |i, cx| i.set_text(&resource.description, cx));
        for (input, which) in [(&title, 0), (&description, 1)] {
            cx.subscribe(input, move |this, input, _: &Edited, cx| {
                let text = input.read(cx).text().to_owned();
                if let Some(d) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()).and_then(|o| o.resource_dialog.as_mut()) {
                    if which == 0 {
                        d.resource.title = text;
                    } else {
                        d.resource.description = text;
                    }
                }
                cx.notify();
            })
            .detach();
        }
        if previous.is_none() {
            title.read(cx).focus(window);
        }
        if let Some(o) = self.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
            o.resource_dialog = Some(ResourceDraft { previous, resource, title, description });
            cx.notify();
        }
    }

    /// Channels @all can read but not write in, minus those already used.
    fn orientation_resource_channels(&self, current: &str) -> Vec<(String, String)> {
        let Some(o) = self.server_settings.as_ref().and_then(|s| s.orientation.as_ref()) else { return Vec::new() };
        self.ss_orientation_channels()
            .into_iter()
            .filter(|c| matches!(c.2.as_str(), "text" | "rules" | "announcement"))
            .filter(|c| o.blocks.as_ref().map(|b| matches!(b.get(&c.0).map(String::as_str), Some("send" | "type"))).unwrap_or(true))
            .filter(|c| c.0 == current || !o.config.guide.resource_channel_ids.contains(&c.0))
            .map(|c| (c.0, c.1))
            .collect()
    }

    pub(crate) fn ss_resource_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.server_settings.as_ref()?.orientation.as_ref()?.resource_dialog.as_ref()?;
        let (previous, resource, title_input, desc_input) = (d.previous.clone(), d.resource.clone(), d.title.clone(), d.description.clone());
        let existing = previous.is_some();
        let channels = self.orientation_resource_channels(previous.as_deref().unwrap_or(""));
        let valid = !resource.channel_id.is_empty() && !resource.title.trim().is_empty();
        let sections = |n: usize, key: &'static str, required: bool| Self::dialog_label(&format!("{n}. {}", tr(key)), required);
        let channel_names = channels.clone();
        let body = div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(sections(1, "orientation.resourceChannel", true))
                    .child(self.orientation_channel_dropdown(
                        "ss-resource-channel",
                        &resource.channel_id,
                        channels,
                        move |this, value, cx| {
                            let name = channel_names.iter().find(|c| c.0 == value).map(|c| c.1.clone()).unwrap_or_default();
                            let mut set_title = None;
                            if let Some(d) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()).and_then(|o| o.resource_dialog.as_mut()) {
                                d.resource.channel_id = value;
                                if d.resource.title.is_empty() {
                                    d.resource.title = name.clone();
                                    set_title = Some((d.title.clone(), name));
                                }
                            }
                            if let Some((input, name)) = set_title {
                                input.update(cx, |i, cx| i.set_text(&name, cx));
                            }
                        },
                        cx,
                    ))
                    .child(Self::dialog_note("orientation.resourceChannelNote")),
            )
            .child(Self::dialog_rule())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(sections(2, "orientation.resourceName", true))
                    .child(crate::ui::Field::new("ss-resource-title", &title_input).box_height(44.0)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(sections(3, "orientation.resourceDescription", false))
                    .child(crate::ui::Field::new("ss-resource-description", &desc_input).box_height(84.0)),
            )
            .child(Self::dialog_rule())
            .child(self.orientation_image_upload("ss-resource-image", format!("4. {}", tr("orientation.imageTitle")), resource.icon_url.clone(), Asset::ResourceDraft, false, cx))
            .into_any_element();
        Some(self.orientation_dialog(
            "ss-resource-dialog",
            tr(if existing { "orientation.editResource" } else { "orientation.addResource" }),
            body,
            previous.clone().map(|channel| {
                Box::new(move |this: &mut HomeView, cx: &mut Context<HomeView>| {
                    let id = channel.clone();
                    this.ss_orientation_change(
                        move |c| {
                            c.guide.resource_channel_ids.retain(|i| i != &id);
                            c.guide.resources.retain(|r| r.channel_id != id);
                        },
                        cx,
                    );
                    this.ss_resource_close(cx);
                }) as Box<dyn Fn(&mut HomeView, &mut Context<HomeView>)>
            }),
            valid,
            Box::new(|this, cx| {
                let Some(d) = this.server_settings.as_ref().and_then(|s| s.orientation.as_ref()).and_then(|o| o.resource_dialog.as_ref()) else { return };
                let (previous, mut resource) = (d.previous.clone(), d.resource.clone());
                resource.title = resource.title.trim().to_owned();
                resource.description = resource.description.trim().to_owned();
                this.ss_orientation_change(
                    move |c| {
                        // the old and the new channel leave the lists, the resource goes back where the old one was
                        let drop = [previous.clone(), Some(resource.channel_id.clone())];
                        let ids: Vec<String> = c.guide.resource_channel_ids.iter().filter(|id| !drop.contains(&Some((*id).clone()))).cloned().collect();
                        let position = previous.as_ref().and_then(|p| c.guide.resource_channel_ids.iter().position(|i| i == p));
                        let mut next = ids.clone();
                        match position {
                            Some(at) => next.insert(at.min(next.len()), resource.channel_id.clone()),
                            None => next.push(resource.channel_id.clone()),
                        }
                        c.guide.resource_channel_ids = next;
                        c.guide.resources.retain(|r| !drop.contains(&Some(r.channel_id.clone())));
                        c.guide.resources.push(resource);
                    },
                    cx,
                );
                this.ss_resource_close(cx);
            }),
            Box::new(|this, cx| {
                this.ss_resource_close(cx);
            }),
            cx,
        ))
    }

    pub(crate) fn ss_resource_close(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(o) = self.server_settings.as_mut().and_then(|s| s.orientation.as_mut()).filter(|o| o.resource_dialog.is_some()) else { return false };
        o.resource_dialog = None;
        cx.notify();
        true
    }

    // ---- WelcomeDialog ----

    fn ss_welcome_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(o) = self.server_settings.as_ref().and_then(|s| s.orientation.as_ref()) else { return };
        let (author, message) = (o.config.guide.welcome_author_id.clone(), o.config.guide.welcome.clone());
        let text = field(tr("orientation.welcomeText"), 2000, true, cx);
        text.update(cx, |i, cx| i.set_text(&message, cx));
        cx.subscribe(&text, |_, _, _: &Edited, cx| cx.notify()).detach();
        text.read(cx).focus(window);
        if let Some(o) = self.server_settings.as_mut().and_then(|s| s.orientation.as_mut()) {
            o.welcome_dialog = Some(WelcomeDraft { author, text });
            cx.notify();
        }
    }

    pub(crate) fn ss_welcome_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.server_settings.as_ref()?.orientation.as_ref()?.welcome_dialog.as_ref()?;
        let (author, text_input) = (d.author.clone(), d.text.clone());
        let o = self.server_settings.as_ref()?.orientation.as_ref()?;
        let has_message = !o.config.guide.welcome.is_empty();
        let mut people = o.authors.clone();
        if let Some(me) = self.data().map(|d| &d.me) {
            if !people.iter().any(|a| a.0 == me.id.to_string()) {
                people.insert(0, (me.id.to_string(), me.display_name.clone().unwrap_or_else(|| me.username.clone())));
            }
        }
        let message = text_input.read(cx).text().trim().to_owned();
        let valid = !author.is_empty() && !message.is_empty();
        let mut select = Select::new("ss-welcome-author", (!author.is_empty()).then(|| SharedString::from(author.clone())))
            .placeholder(tr("orientation.selectPlaceholder"))
            .full_width();
        if !author.is_empty() && !people.iter().any(|p| p.0 == author) {
            select = select.option(author.clone(), t_format("orientation.unavailableOption", &[("id", &author)]));
        }
        for (id, name) in people {
            select = select.option(id, name);
        }
        let body = div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(Self::dialog_label(tr("orientation.welcomeAuthor"), true))
                    .child(Self::dialog_note("orientation.welcomeAuthorNote"))
                    .child(select.on_change(cx.listener(|this, value: &SharedString, _, cx| {
                        if let Some(d) = this.server_settings.as_mut().and_then(|s| s.orientation.as_mut()).and_then(|o| o.welcome_dialog.as_mut()) {
                            d.author = value.to_string();
                        }
                        cx.notify();
                    }))),
            )
            .child(Self::dialog_rule())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(Self::dialog_label(tr("orientation.welcomeMessage"), true))
                    .child(Self::dialog_note("orientation.welcomeMessageNote"))
                    .child(crate::ui::Field::new("ss-welcome-message", &text_input).box_height(150.0)),
            )
            .into_any_element();
        Some(self.orientation_dialog(
            "ss-welcome-dialog",
            tr(if has_message { "orientation.editWelcome" } else { "orientation.createWelcome" }),
            body,
            has_message.then(|| {
                Box::new(|this: &mut HomeView, cx: &mut Context<HomeView>| {
                    this.ss_orientation_change(
                        |c| {
                            c.guide.welcome = String::new();
                            c.guide.welcome_author_id = String::new();
                        },
                        cx,
                    );
                    this.ss_welcome_close(cx);
                }) as Box<dyn Fn(&mut HomeView, &mut Context<HomeView>)>
            }),
            valid,
            Box::new(|this, cx| {
                let Some(d) = this.server_settings.as_ref().and_then(|s| s.orientation.as_ref()).and_then(|o| o.welcome_dialog.as_ref()) else { return };
                let (author, text) = (d.author.clone(), d.text.read(cx).text().trim().to_owned());
                this.ss_orientation_change(
                    move |c| {
                        c.guide.welcome = text;
                        c.guide.welcome_author_id = author;
                    },
                    cx,
                );
                this.ss_welcome_close(cx);
            }),
            Box::new(|this, cx| {
                this.ss_welcome_close(cx);
            }),
            cx,
        ))
    }

    pub(crate) fn ss_welcome_close(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(o) = self.server_settings.as_mut().and_then(|s| s.orientation.as_mut()).filter(|o| o.welcome_dialog.is_some()) else { return false };
        o.welcome_dialog = None;
        cx.notify();
        true
    }

    /// The dialogs of the guide step (added as overlays by the settings panel).
    pub(crate) fn ss_orientation_dialogs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        out.extend(self.ss_answer_dialog(window, cx));
        out.extend(self.ss_task_dialog(cx));
        out.extend(self.ss_resource_dialog(cx));
        out.extend(self.ss_welcome_dialog(cx));
        out
    }

    pub(crate) fn ss_orientation_close_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        self.ss_welcome_close(cx) || self.ss_resource_close(cx) || self.ss_task_close(cx) || self.ss_answer_close(cx)
    }
}
