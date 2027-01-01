use super::{pictures, poll_wire, Scope};
use crate::{
    app_api::{ApiError, AppApi, Message},
    home::HomeView,
    i18n::tr,
    input::{Edited, TextInput},
    rest::polls::PollVotersResponse,
    theme::{alpha, tw, Theme},
    ui::{icon, SimpleTooltip},
};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

struct Picture {
    data: String,
    description: Entity<TextInput>,
    image: Arc<gpui::Image>,
}

#[derive(Default)]
pub(crate) struct PollPictures {
    attached: HashMap<gpui::EntityId, Picture>,
    pending: HashMap<gpui::EntityId, u64>,
    failed: HashSet<gpui::EntityId>,
}

impl PollPictures {
    #[cfg(debug_assertions)]
    pub(crate) fn sample(file: &str) -> Option<String> {
        pictures::load(
            &std::path::Path::new(env!("JUBBIO_SHARED_SRC"))
                .join("../public/rooms")
                .join(file),
        )
    }

    #[cfg(debug_assertions)]
    pub(crate) fn sample_description(&self, answer: &Entity<TextInput>) -> Option<Entity<TextInput>> {
        self.attached.get(&answer.entity_id()).map(|p| p.description.clone())
    }

    pub(in crate::chat) fn begin(&mut self, input: &Entity<TextInput>) -> u64 {
        let key = input.entity_id();
        let operation = crate::navigation::next_request_epoch();
        self.failed.remove(&key);
        self.pending.insert(key, operation);
        operation
    }

    pub(crate) fn remove(&mut self, input: &Entity<TextInput>) {
        self.attached.remove(&input.entity_id());
        self.pending.remove(&input.entity_id());
        self.failed.remove(&input.entity_id());
    }

    pub(crate) fn failed(&self, input: &Entity<TextInput>) -> bool {
        self.failed.contains(&input.entity_id())
    }

    fn rows<'a>(
        &'a self,
        answers: &'a [Entity<TextInput>],
        cx: &'a gpui::App,
    ) -> impl Iterator<Item = poll_wire::DraftAnswer<'a>> + 'a {
        answers.iter().map(move |input| {
            let picture = self
                .attached
                .get(&input.entity_id())
                .map(|p| (p.data.as_str(), p.description.read(cx).text()));
            (input.read(cx).text(), picture)
        })
    }

    pub(crate) fn invalid_reason(
        &self,
        question: &str,
        answers: &[Entity<TextInput>],
        duration: i64,
        cx: &Context<HomeView>,
    ) -> Option<&'static str> {
        if !self.pending.is_empty() {
            return Some("common.loading");
        }
        poll_wire::invalid_reason(question, self.rows(answers, cx), duration)
    }

    pub(crate) fn payload(
        &self,
        question: &str,
        answers: &[Entity<TextInput>],
        duration: i64,
        options: [bool; 3],
        cx: &Context<HomeView>,
    ) -> Option<Value> {
        if !self.pending.is_empty() {
            return None;
        }
        poll_wire::payload(question, self.rows(answers, cx), duration, options)
    }
}

fn jpeg(bytes: Vec<u8>) -> Arc<gpui::Image> {
    Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Jpeg, bytes))
}

pub(crate) fn answer_picture(answer: &Value) -> Option<Arc<gpui::Image>> {
    let alt = answer["image_alt"].as_str()?.trim();
    pictures::decode(answer["image_data"].as_str()?, alt).map(jpeg)
}

impl HomeView {
    /// The thumbnail opens the picker again. Removing it is a separate target.
    pub(crate) fn poll_picture_controls(
        &self,
        answer: &Entity<TextInput>,
        index: usize,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> (AnyElement, Option<Entity<TextInput>>) {
        let Some(creator) = self.message_ui.poll_creator.as_ref() else {
            return (div().into_any_element(), None);
        };
        let key = answer.entity_id();
        let pending = creator.pictures.pending.contains_key(&key);
        let picture = creator.pictures.attached.get(&key);
        let busy = creator.busy || pending;
        let request = creator.request;
        let input = answer.clone();
        let label = if pending {
            "common.loading"
        } else if picture.is_some() {
            "profile.changeImage"
        } else {
            "conversation.pollImage"
        };
        let group = gpui::SharedString::from(format!("poll-image-hover-{index}"));
        let mut picker = div()
            .id(("poll-image", index))
            .group(group.clone())
            .debug_selector(|| format!("poll-image-{index}"))
            .relative()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .overflow_hidden()
            .simple_tooltip(
                format!("poll-image-tip-{index}"),
                format!("{} {}", tr(label), index + 1),
            )
            .when(creator.busy, |s| s.opacity(0.55))
            .when(!busy, |s| {
                s.cursor_pointer()
                    .tab_index(0)
                    .focus(|s| s.border_1().border_color(Theme::accent_primary()))
                    .hover(|h| h.bg(Theme::interactive_hover()).border_color(Theme::accent_primary()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let current = this.message_ui.poll_creator.as_ref().is_some_and(|c| {
                            !c.busy
                                && c.request == request
                                && c.answers.contains(&input)
                                && !c.pictures.pending.contains_key(&key)
                        });
                        if current {
                            this.pick_poll_picture(input.clone(), request, cx);
                        }
                    }))
            });
        let frame = div().relative().flex_none();
        let loading = pending.then(|| {
            div()
                .absolute()
                .inset_0()
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .bg(alpha(tw::black(), 0.4))
                .debug_selector(|| format!("poll-picture-loading-{index}"))
                .child(crate::ui::spinner(
                    format!("poll-image-spinner-{index}"),
                    16.,
                    tw::white(),
                ))
        });
        let Some(picture) = picture else {
            picker = picker
                .border_1()
                .border_dashed()
                .border_color(Theme::border_strong())
                .bg(Theme::surface_raised())
                .when(!pending, |s| {
                    s.child(icon(
                        "icons/solar-gallery-bold-duotone.svg",
                        20.,
                        Theme::text_tertiary(),
                    ))
                });
            return (
                frame.size(px(36.)).child(picker).children(loading).into_any_element(),
                None,
            );
        };
        let input = answer.clone();
        let remove = div()
            .id(("poll-remove-image", index))
            .debug_selector(|| format!("poll-remove-image-{index}"))
            .absolute()
            .top(px(-4.))
            .right(px(-4.))
            .size(px(22.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(alpha(tw::black(), 0.8))
            .border_1()
            .border_color(alpha(tw::white(), 0.25))
            .child(icon("icons/lucide-x.svg", 14., tw::white()))
            .simple_tooltip(
                format!("poll-remove-image-tip-{index}"),
                format!("{} {}", tr("conversation.removeImage"), index + 1),
            )
            .when(!busy, |s| {
                s.cursor_pointer()
                    .tab_index(0)
                    .focus(|s| s.border_color(Theme::accent_primary()))
                    .hover(|h| h.bg(tw::black()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(creator) = this.message_ui.poll_creator.as_mut().filter(|c| {
                            !c.busy
                                && c.request == request
                                && c.answers.contains(&input)
                                && !c.pictures.pending.contains_key(&key)
                        }) {
                            creator.pictures.remove(&input);
                            cx.notify();
                        }
                    }))
            });
        picker = picker
            .bg(Theme::surface_inset())
            .child(
                gpui::img(picture.image.clone())
                    .size_full()
                    .rounded(px(8.))
                    .object_fit(gpui::ObjectFit::Cover),
            )
            .when(!busy, |s| {
                s.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(8.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .invisible()
                        .group_hover(group, |h| h.visible())
                        .bg(alpha(tw::black(), 0.5))
                        .child(icon(crate::ui::action_icons::EDIT, 20., tw::white())),
                )
            });
        (
            frame
                .w(px(if compact { 76. } else { 96. }))
                .h(px(64.))
                .child(picker)
                .children(loading)
                .child(remove)
                .into_any_element(),
            Some(picture.description.clone()),
        )
    }

    fn pick_poll_picture(&mut self, answer: Entity<TextInput>, dialog: u64, cx: &mut Context<Self>) {
        let Some(creator) = self.message_ui.poll_creator.as_mut() else {
            return;
        };
        let operation = creator.pictures.begin(&answer);
        let generation = self.realtime.generation;
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("conversation.pollImage").into()),
            filters: vec![(
                tr("dragDrop.images").into(),
                vec!["png".into(), "jpeg".into(), "jpg".into(), "webp".into()],
            )],
        });
        cx.spawn(async move |view, cx| {
            let path = prompt
                .await
                .ok()
                .and_then(Result::ok)
                .flatten()
                .and_then(|mut paths| paths.pop());
            let selected = path.is_some();
            let data = if let Some(path) = path {
                cx.background_executor()
                    .spawn(async move { pictures::load(&path) })
                    .await
            } else {
                None
            };
            let _ = view.update(cx, |view, cx| {
                if generation != view.realtime.generation {
                    return;
                }
                view.finish_poll_picture(answer, dialog, operation, selected, data, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_poll_picture(
        &mut self,
        answer: Entity<TextInput>,
        dialog: u64,
        operation: u64,
        selected: bool,
        data: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let key = answer.entity_id();
        let Some(creator) = self.message_ui.poll_creator.as_mut().filter(|c| {
            c.request == dialog && c.answers.contains(&answer) && c.pictures.pending.get(&key) == Some(&operation)
        }) else {
            return;
        };
        creator.pictures.pending.remove(&key);
        creator.pictures.failed.remove(&key);
        if let Some((data, image)) = data.and_then(|data| {
            let image = jpeg(pictures::decode(&data, "preview")?);
            Some((data, image))
        }) {
            let description = cx.new(|cx| {
                TextInput::new(format!("{} *", tr("conversation.imageAlt")), false, cx)
                    .with_max_len(160)
                    .with_text_size(12.)
                    .with_multiline()
                    .with_multiline_height(16.)
                    .with_colors(Theme::text_secondary(), Theme::text_tertiary())
            });
            cx.subscribe(&description, |_, _, _: &Edited, cx| cx.notify()).detach();
            creator.pictures.attached.insert(
                key,
                Picture {
                    data,
                    image,
                    description,
                },
            );
        } else if selected {
            creator.pictures.failed.insert(key);
        }
        cx.notify();
    }

    // GPUI's test platform has no file picker. Exercise the same completion path with a local JPEG.
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn supply_poll_picture_for_test(&mut self, index: usize, data: Option<String>, cx: &mut Context<Self>) {
        let creator = self.message_ui.poll_creator.as_mut().expect("open poll");
        let request = creator.request;
        let answer = creator.answers[index].clone();
        let operation = creator.pictures.begin(&answer);
        self.finish_poll_picture(answer, request, operation, true, data, cx);
    }
}

pub(crate) fn create_poll(api: &AppApi, scope: &Scope, poll: Value) -> Result<Value, ApiError> {
    api.request_json(
        reqwest::Method::POST,
        &poll_wire::send_path(scope.0.as_deref(), &scope.1),
        &json!({"poll":poll}),
    )
}

pub(crate) fn voters(
    api: &AppApi,
    guild: &str,
    channel: &str,
    id: &str,
    answer: &str,
    offset: i64,
) -> Result<PollVotersResponse, ApiError> {
    api.get(
        &poll_wire::voters_path(Some(guild), channel, id, answer),
        vec![("limit", "25".to_owned()), ("offset", offset.to_string())],
    )
}

pub(crate) fn end_poll(api: &AppApi, guild: &str, channel: &str, id: &str) -> Result<Value, ApiError> {
    api.request_json(
        reqwest::Method::POST,
        &poll_wire::end_path(Some(guild), channel, id),
        &json!({}),
    )
}

impl HomeView {
    pub(crate) fn group_poll_channel(&self, channel: &str) -> bool {
        self.data()
            .is_some_and(|data| data.dms.iter().any(|dm| dm.channel_id == channel && dm.is_group))
    }

    pub(crate) fn poll_in_scope(&self, message: &Message) -> bool {
        !self.message_ui.poll_cards.verifying.contains(&message.id)
            && self.can_read_chat_history()
            && self.open_scope().is_some_and(|(guild, channel)| {
                channel == message.channel_id
                    && match guild {
                        Some(guild) => guild == message.guild_id,
                        None => matches!(message.guild_id.as_str(), "" | "0") && self.group_poll_channel(&channel),
                    }
            })
    }

    pub(crate) fn poll_voters_allowed(&self, message: &Message) -> bool {
        self.poll_in_scope(message)
            && self
                .open_rows()
                .and_then(|rows| rows.iter().find(|row| row.id == message.id))
                .and_then(|row| row.poll.as_ref())
                .is_some_and(|poll| {
                    poll_wire::voters_visible(poll) && message.poll.as_ref().is_some_and(|p| p["id"] == poll["id"])
                })
    }

    pub(crate) fn group_poll_changed(&mut self, data: &Value, cx: &mut Context<Self>) {
        let Some(channel) = crate::wire::id(&data["channel_id"]) else {
            return;
        };
        let Some(id) = crate::wire::id(&data["message_id"]) else {
            return;
        };
        if self.open_scope() != Some((None, channel.clone())) || !self.group_poll_channel(&channel) {
            return;
        }
        self.refresh_open_poll(&id, false, cx);
    }

    pub(crate) fn apply_guild_poll_event(&mut self, kind: &str, data: &Value, cx: &mut Context<Self>) {
        let Some((Some(guild), channel)) = self.open_scope() else {
            return;
        };
        let Some(id) = crate::wire::id(&data["message_id"]) else {
            return;
        };
        if !self.can_read_chat_history()
            || crate::wire::id(&data["guild_id"]).is_some_and(|g| g != guild)
            || crate::wire::id(&data["channel_id"]).is_some_and(|c| c != channel)
            || self.message_ui.poll_cards.verifying.contains(&id)
        {
            return;
        }
        if kind != "poll_ended" && self.message_ui.polls_voting.contains_key(&id) {
            self.refresh_open_poll(&id, false, cx);
            return;
        }
        let me = self.data().map(|data| data.me.id.to_string());
        let answer = crate::wire::id(&data["user_id"])
            .filter(|voter| Some(voter) == me.as_ref())
            .and_then(|_| crate::wire::id(&data["answer_id"]));
        let Some(poll) = self
            .open_rows_mut()
            .and_then(|rows| rows.iter_mut().find(|row| row.id == id && row.channel_id == channel))
            .and_then(|row| row.poll.as_mut())
        else {
            return;
        };
        let event = poll_wire::apply_event(poll, kind, data, answer);
        if event == poll_wire::PollEvent::Ignored {
            return;
        }
        self.message_ui.poll_refreshes.remove(&id);
        self.sync_poll_voter_counts(&id, cx);
        if event == poll_wire::PollEvent::NeedsDetail {
            self.refresh_open_poll(&id, false, cx);
        }
        cx.notify();
    }

    /// A forbidden vote can mean either a closed poll or revoked access. Hide
    /// the cached data until the membership-checked read distinguishes them.
    pub(crate) fn refresh_open_poll(&mut self, id: &str, check_access: bool, cx: &mut Context<Self>) {
        let Some(scope) = self.open_scope() else { return };
        if !self.can_read_chat_history()
            || (scope.0.is_none() && !self.group_poll_channel(&scope.1))
            || !self.open_rows().is_some_and(|rows| {
                rows.iter()
                    .any(|row| row.id == id && row.channel_id == scope.1 && row.poll.is_some())
            })
        {
            return;
        }
        let id = id.to_owned();
        if check_access {
            self.message_ui.poll_cards.verifying.insert(id.clone());
            self.discard_stale_poll_details();
            cx.notify();
        }
        let request = crate::navigation::next_request_epoch();
        self.message_ui.poll_refreshes.insert(id.clone(), request);
        if self.message_ui.polls_voting.contains_key(&id) {
            return;
        }
        let generation = self.realtime.generation;
        let path = poll_wire::poll_path(scope.0.as_deref(), &scope.1, &id);
        self.run_in_background(
            move |api| api.silent_json::<Value>(reqwest::Method::GET, &path, None),
            move |view, response, cx| {
                if view.realtime.generation != generation || view.message_ui.poll_refreshes.get(&id) != Some(&request) {
                    return;
                }
                view.message_ui.poll_refreshes.remove(&id);
                if view.open_scope().as_ref() != Some(&scope)
                    || (scope.0.is_none() && !view.group_poll_channel(&scope.1))
                {
                    view.message_ui.poll_cards.verifying.remove(&id);
                    return;
                }
                view.receive_poll(&id, response, cx);
            },
            cx,
        );
    }

    pub(crate) fn receive_poll_write(
        &mut self,
        id: &str,
        response: Result<Value, ApiError>,
        invalidated: bool,
        cx: &mut Context<Self>,
    ) {
        let recovery = poll_wire::after_write(response.as_ref().err().and_then(|error| error.status), invalidated);
        if response.is_ok() {
            self.receive_poll(id, response, cx);
        }
        match recovery {
            poll_wire::Recovery::Keep => {}
            poll_wire::Recovery::Refresh => self.refresh_open_poll(id, false, cx),
            poll_wire::Recovery::CheckAccess => self.refresh_open_poll(id, true, cx),
        }
    }

    pub(crate) fn receive_poll(&mut self, id: &str, response: Result<Value, ApiError>, cx: &mut Context<Self>) {
        let denied = response.as_ref().is_err_and(|e| matches!(e.status, Some(403 | 404)));
        let checking = self.message_ui.poll_cards.verifying.remove(id);
        if let Some(row) = self
            .open_rows_mut()
            .and_then(|rows| rows.iter_mut().find(|r| r.id == id))
        {
            if denied || (checking && response.is_err()) {
                row.poll = None;
            } else if let Ok(value) = response {
                if row
                    .poll
                    .as_ref()
                    .is_some_and(|current| poll_wire::same_poll(current, &value, id))
                {
                    row.poll = Some(value);
                } else if checking {
                    row.poll = None;
                }
            }
        }
        self.sync_poll_voter_counts(id, cx);
        cx.notify();
    }

    pub fn vote_poll(&mut self, message_id: String, answer_id: String, remove: bool, cx: &mut Context<Self>) {
        let Some(scope) = self.open_scope() else { return };
        let Some(message) = self
            .open_rows()
            .and_then(|rows| rows.iter().find(|row| row.id == message_id))
        else {
            return;
        };
        if !self.poll_in_scope(message) || self.message_ui.read_only {
            return;
        }
        let Some(poll) = message.poll.as_ref() else { return };
        if !poll_wire::active(poll, super::policy::now())
            || self.poll_ending(&message_id)
            || self.message_ui.polls_voting.contains_key(&message_id)
            || poll["my_votes"]
                .as_array()
                .is_some_and(|v| v.iter().any(|a| a == answer_id.as_str()))
                != remove
            || !poll["answers"]
                .as_array()
                .is_some_and(|answers| answers.iter().any(|a| a["id"] == answer_id.as_str()))
            || !self.guard_message_moderation(scope.0.as_deref(), cx)
        {
            return;
        }
        let method = if remove {
            reqwest::Method::DELETE
        } else {
            reqwest::Method::PUT
        };
        let path = poll_wire::vote_path(scope.0.as_deref(), &scope.1, &message_id, &answer_id, remove);
        self.message_ui.poll_refreshes.remove(&message_id);
        self.message_ui
            .polls_voting
            .insert(message_id.clone(), answer_id.clone());
        let generation = self.realtime.generation;
        self.run_in_background(
            move |api| api.request_json(method, &path, &json!({})),
            move |view, result, cx| {
                if generation != view.realtime.generation
                    || view.message_ui.polls_voting.get(&message_id) != Some(&answer_id)
                {
                    return;
                }
                view.message_ui.polls_voting.remove(&message_id);
                let race = view.message_ui.poll_refreshes.remove(&message_id).is_some();
                if view.open_scope().as_ref() != Some(&scope)
                    || (scope.0.is_none() && !view.group_poll_channel(&scope.1))
                {
                    view.message_ui.poll_cards.verifying.remove(&message_id);
                    return;
                }
                // An invalidation can race this mutation. A fresh membership-checked
                // read supersedes stale counts, never infer a voter from an event.
                view.receive_poll_write(&message_id, result, race, cx);
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn forget_chat_suggestions(&mut self, channel: &str, cx: &mut Context<Self>) {
        self.restart_dm_search(cx);
        if self.open_scope().is_some_and(|(_, current)| current == channel) {
            self.message_pins = Default::default();
            self.message_ui.timed = Default::default();
            self.message_ui.poll_refreshes.clear();
            self.message_ui.polls_voting.clear();
            self.message_ui.poll_cards = Default::default();
            self.message_ui.poll_details = None;
            self.message_ui.poll_creator = None;
        }
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    #[gpui::test]
    fn poll_picture_completion_requires_its_original_dialog_row_and_operation(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            jubbio_ui::init(cx);
            crate::input::bind_keys(cx);
        });
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut view = HomeView::create(cx, false);
            view.bench_start("chat-history".into(), cx);
            view.bench = None;
            view.bench_polls_forum("poll-compose-empty", cx);
            view
        });
        cx.update(|_, cx| {
            view.update(cx, |view, cx| {
                let creator = view.message_ui.poll_creator.as_mut().unwrap();
                let dialog = creator.request;
                let row = creator.answers[0].clone();
                let key = row.entity_id();
                let stale = creator.pictures.begin(&row);
                let active = creator.pictures.begin(&row);
                assert_eq!(
                    creator.pictures.invalid_reason("Oda?", &creator.answers, 60, cx),
                    Some("common.loading")
                );
                assert!(creator
                    .pictures
                    .payload("Oda?", &creator.answers, 60, [false; 3], cx)
                    .is_none());
                view.finish_poll_picture(row.clone(), dialog.wrapping_add(1), active, true, None, cx);
                view.finish_poll_picture(row.clone(), dialog, stale, true, None, cx);
                let creator = view.message_ui.poll_creator.as_ref().unwrap();
                assert_eq!(creator.pictures.pending.get(&key), Some(&active));
                assert!(!creator.pictures.failed(&row));
                view.finish_poll_picture(row.clone(), dialog, active, false, None, cx);
                let creator = view.message_ui.poll_creator.as_mut().unwrap();
                assert!(creator.pictures.pending.is_empty());
                assert!(!creator.pictures.failed(&row));
                let removed = creator.pictures.begin(&row);
                creator.pictures.remove(&creator.answers.remove(0));
                view.finish_poll_picture(row, dialog, removed, true, None, cx);
                let pictures = &view.message_ui.poll_creator.as_ref().unwrap().pictures;
                assert!(pictures.pending.is_empty() && pictures.failed.is_empty() && pictures.attached.is_empty());
            })
        });
    }
}
