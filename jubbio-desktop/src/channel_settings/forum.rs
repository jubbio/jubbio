//! The Forum tab of the channel settings (`ForumSettingsTab.tsx` + `ForumTagsSettings.tsx`): guidelines, post template,
//! default sort / auto-archive / layout, voting, Q&A, title length and the tag editor (create / edit / delete).
use super::*;
use gpui::relative;
use crate::rest::types::forum::{CreateForumTagPayload, ForumTag, ItemLayout, ItemSortOrder, UpdateForumTagPayload};
use crate::ui::{Button, Dialog, Field};
use jubbio_ui::Select;

const PRESET_COLORS: [&str; 9] = ["#ef4444", "#f97316", "#eab308", "#22c55e", "#06b6d4", "#3b82f6", "#6366f1", "#8b5cf6", "#ec4899"];
const TAG_LIMIT: usize = 25;
const GUIDELINES_MAX: usize = 2000;
const TEMPLATE_MAX: usize = 4000;

/// The open tag dialog (React `tagDialogOpen`, `editingTag`, `tagForm`).
pub struct TagDialog {
    /// `None`: a new tag.
    pub editing: Option<String>,
    pub name: Entity<TextInput>,
    pub hex: Entity<TextInput>,
    pub emoji: String,
    pub color: String,
    pub busy: bool,
}

/// `normalizeGuidelines`: strips `\r` and trailing newlines for the comparison.
pub(super) fn normalize_guidelines(text: &str) -> String {
    text.replace("\r\n", "\n").trim_end_matches('\n').to_owned()
}

impl HomeView {
    /// Creates the text inputs of the tab from the loaded settings (guidelines, post template, title lengths).
    pub(super) fn cs_forum_inputs(&mut self, settings: &ForumSettings, cx: &mut Context<Self>) {
        let tr = crate::i18n::tr;
        let guidelines = cx.new(|cx| {
            let mut input = TextInput::new(tr("forum.settings.guidelinesPlaceholder"), false, cx)
                .with_multiline()
                .with_max_len(GUIDELINES_MAX)
                .with_max_bytes(8000)
                .with_text_size(14.0)
                .with_placeholder_alpha(1.0);
            input.set_text(&normalize_guidelines(&settings.guidelines), cx);
            input
        });
        let template = cx.new(|cx| {
            let mut input = TextInput::new(tr("forum.settings.postTemplatePlaceholder"), false, cx)
                .with_multiline()
                .with_max_len(TEMPLATE_MAX)
                .with_text_size(14.0)
                .with_placeholder_alpha(1.0);
            input.set_text(&settings.post_template, cx);
            input
        });
        let min_title = cx.new(|cx| {
            let mut input = TextInput::new("5", false, cx).with_digits_only().with_max_len(2).with_text_size(14.0);
            input.set_text(&settings.min_title_length.to_string(), cx);
            input
        });
        let max_title = cx.new(|cx| {
            let mut input = TextInput::new("100", false, cx).with_digits_only().with_max_len(3).with_text_size(14.0);
            input.set_text(&settings.max_title_length.to_string(), cx);
            input
        });
        cx.subscribe(&guidelines, |this, input, _: &Edited, cx| {
            let text = input.read(cx).text().to_owned();
            if let Some(forum) = this.channel_settings.as_mut().and_then(|s| s.forum.settings.as_mut()) {
                forum.guidelines = text;
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&template, |this, input, _: &Edited, cx| {
            let text = input.read(cx).text().to_owned();
            if let Some(forum) = this.channel_settings.as_mut().and_then(|s| s.forum.settings.as_mut()) {
                forum.post_template = text;
            }
            cx.notify();
        })
        .detach();
        // `parseInt(value) || 5` / `|| 100`
        cx.subscribe(&min_title, |this, input, _: &Edited, cx| {
            let value = input.read(cx).text().parse::<i64>().ok().filter(|n| *n != 0).unwrap_or(5);
            if let Some(forum) = this.channel_settings.as_mut().and_then(|s| s.forum.settings.as_mut()) {
                forum.min_title_length = value;
            }
            cx.notify();
        })
        .detach();
        cx.subscribe(&max_title, |this, input, _: &Edited, cx| {
            let value = input.read(cx).text().parse::<i64>().ok().filter(|n| *n != 0).unwrap_or(100);
            if let Some(forum) = this.channel_settings.as_mut().and_then(|s| s.forum.settings.as_mut()) {
                forum.max_title_length = value;
            }
            cx.notify();
        })
        .detach();
        if let Some(state) = self.channel_settings.as_mut() {
            state.forum.guidelines = Some(guidelines);
            state.forum.template = Some(template);
            state.forum.min_title = Some(min_title);
            state.forum.max_title = Some(max_title);
        }
    }

    /// Puts the texts of `settings` back into the inputs (after a reset or a save), only where they differ.
    pub(super) fn cs_forum_fill_inputs(&mut self, settings: &ForumSettings, cx: &mut Context<Self>) {
        let Some(state) = self.channel_settings.as_ref() else { return };
        let put = |input: &Option<Entity<TextInput>>, text: String, cx: &mut Context<Self>| {
            if let Some(input) = input {
                if input.read(cx).text() != text {
                    input.update(cx, |input, cx| input.set_text(&text, cx));
                }
            }
        };
        let (guidelines, template, min_title, max_title) =
            (state.forum.guidelines.clone(), state.forum.template.clone(), state.forum.min_title.clone(), state.forum.max_title.clone());
        put(&guidelines, normalize_guidelines(&settings.guidelines), cx);
        put(&template, settings.post_template.clone(), cx);
        put(&min_title, settings.min_title_length.to_string(), cx);
        put(&max_title, settings.max_title_length.to_string(), cx);
    }

    /// Forum tab body (React `ForumSettingsTab`).
    pub(super) fn cs_forum(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let state = self.channel_settings.as_ref().expect("open");
        if !state.forum.loaded {
            return div()
                .py(px(48.0))
                .flex()
                .justify_center()
                .child(crate::ui::spinner("cs-forum-load", 28.0, Theme::text_muted()))
                .into_any_element();
        }
        let (Some(s), Some(guidelines), Some(template), Some(min_title), Some(max_title)) = (
            state.forum.settings.clone(),
            state.forum.guidelines.clone(),
            state.forum.template.clone(),
            state.forum.min_title.clone(),
            state.forum.max_title.clone(),
        ) else {
            // the load failed: `common.error` + retry
            return div()
                .p(px(24.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_color(Theme::text_secondary())
                .child(tr("common.error"))
                .child(
                    div()
                        .id("cs-forum-retry")
                        .cursor_pointer()
                        .underline()
                        .child(tr("common.retry"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let target = this.channel_settings.as_mut().map(|state| {
                                state.forum.loaded = false;
                                (state.guild_id.clone(), state.channel_id.clone())
                            });
                            if let Some((guild, channel)) = target {
                                this.load_channel_forum(guild, channel, cx);
                            }
                            cx.notify();
                        })),
                )
                .into_any_element();
        };
        let guidelines_len = guidelines.read(cx).text().encode_utf16().count();
        let template_len = template.read(cx).text().encode_utf16().count();

        let header = |icon: &'static str, title: &'static str, description: &'static str| {
            crate::ui::SectionHeader::new(tr(title)).icon(icon).description(tr(description)).mb(8.0).element()
        };

        let mut sort = Select::new("cs-forum-sort", Some(SharedString::from(sort_value(&s.default_sort_order)))).full_width();
        for (value, key) in [
            ("latest_activity", "forum.sort.latestActivity"),
            ("creation_date", "forum.sort.creationDate"),
            ("most_votes", "forum.sort.mostVotes"),
            ("most_replies", "forum.sort.mostReplies"),
        ] {
            sort = sort.option(value.to_owned(), tr(key).to_owned());
        }
        let sort = sort.on_change(cx.listener(|this, value: &SharedString, _, cx| {
            if let Some(forum) = this.channel_settings.as_mut().and_then(|s| s.forum.settings.as_mut()) {
                forum.default_sort_order = match value.as_ref() {
                    "creation_date" => ItemSortOrder::CreationDate,
                    "most_votes" => ItemSortOrder::MostVotes,
                    "most_replies" => ItemSortOrder::MostReplies,
                    _ => ItemSortOrder::LatestActivity,
                };
            }
            cx.notify();
        }));

        let mut archive = Select::new("cs-forum-archive", Some(SharedString::from(s.default_auto_archive_duration.to_string()))).full_width();
        for (minutes, key) in [
            (0, "forum.settings.archiveAfter.0"),
            (60, "forum.settings.archiveAfter.60"),
            (1440, "forum.settings.archiveAfter.1440"),
            (4320, "forum.settings.archiveAfter.4320"),
            (10080, "forum.settings.archiveAfter.10080"),
        ] {
            archive = archive.option(minutes.to_string(), tr(key).to_owned());
        }
        let archive = archive.on_change(cx.listener(|this, value: &SharedString, _, cx| {
            if let (Some(forum), Ok(minutes)) = (this.channel_settings.as_mut().and_then(|s| s.forum.settings.as_mut()), value.parse::<i64>()) {
                forum.default_auto_archive_duration = minutes;
            }
            cx.notify();
        }));

        // Layout: two radio rows and a preview of the chosen layout.
        let layout_row = |id: &'static str, layout: ItemLayout, key: &'static str, cx: &mut Context<Self>| {
            let selected = s.default_layout == layout;
            div()
                .id(id)
                .w_full()
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(16.0))
                .py(px(12.0))
                .cursor_pointer()
                .when(selected, |row| row.bg(Theme::accent_subtle()))
                .child(
                    div()
                        .size(px(16.0))
                        .flex_none()
                        .rounded_full()
                        .border_2()
                        .border_color(if selected { Theme::accent_primary() } else { Theme::border_strong() })
                        .when(selected, |dot| dot.bg(Theme::accent_primary()))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(selected, |dot| dot.child(div().size(px(6.0)).rounded_full().bg(Theme::surface_raised()))),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .font(crate::theme::inter(FontWeight::MEDIUM))
                        .text_color(if selected { Theme::accent_primary_text() } else { Theme::text_secondary() })
                        .child(tr(key)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(forum) = this.channel_settings.as_mut().and_then(|s| s.forum.settings.as_mut()) {
                        forum.default_layout = layout.clone();
                    }
                    cx.notify();
                }))
        };
        let layouts = div()
            .w_full()
            .flex()
            .gap(px(16.0))
            .child(
                div()
                    .w(relative(0.65))
                    .flex_none()
                    .rounded(px(12.0))
                    .bg(alpha(Theme::surface_raised(), 0.5))
                    .border_1()
                    .border_color(Theme::border_default())
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(layout_row("cs-forum-layout-list", ItemLayout::List, "forum.layout.list", cx))
                    .child(div().h(px(1.0)).bg(Theme::border_default()))
                    .child(layout_row("cs-forum-layout-gallery", ItemLayout::Gallery, "forum.layout.gallery", cx)),
            )
            .child(div().w(relative(0.35)).h(px(180.0)).child(layout_preview(s.default_layout == ItemLayout::Gallery)));

        let voting_rows = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(toggle_row(
                "cs-forum-voting",
                tr("forum.settings.allowVoting"),
                tr("forum.settings.allowVotingToggleDesc"),
                s.allow_voting,
                cx.listener({
                    let on = s.allow_voting;
                    move |this, _, _, cx| {
                        if let Some(forum) = this.channel_settings.as_mut().and_then(|s| s.forum.settings.as_mut()) {
                            forum.allow_voting = !on;
                        }
                        cx.notify();
                    }
                }),
            ))
            .when(s.allow_voting, |rows| {
                rows.child(toggle_row(
                    "cs-forum-downvotes",
                    tr("forum.settings.allowDownvotes"),
                    tr("forum.settings.allowDownvotesDesc"),
                    s.allow_downvotes,
                    cx.listener({
                        let on = s.allow_downvotes;
                        move |this, _, _, cx| {
                            if let Some(forum) = this.channel_settings.as_mut().and_then(|s| s.forum.settings.as_mut()) {
                                forum.allow_downvotes = !on;
                            }
                            cx.notify();
                        }
                    }),
                ))
            });

        let titles = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(div().w(px(80.0)).child(Field::new("cs-forum-min-title", &min_title).box_height(36.0)))
            .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child("—"))
            .child(div().w(px(80.0)).child(Field::new("cs-forum-max-title", &max_title).box_height(36.0)));

        let tags = self.cs_forum_tags(&s, cx);

        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(32.0))
            .child(
                div()
                    .child(header("icons/solar-document-text-bold-duotone.svg", "forum.settings.guidelines", "forum.settings.guidelinesDesc"))
                    .child(Field::new("cs-forum-guidelines", &guidelines).box_height(140.0))
                    .child(crate::server_settings::counter(guidelines_len, GUIDELINES_MAX)),
            )
            .child(separator())
            .child(
                div()
                    .child(header("icons/solar-file-text-bold-duotone.svg", "forum.settings.postTemplate", "forum.settings.postTemplateDesc"))
                    .child(Field::new("cs-forum-template", &template).box_height(160.0))
                    .child(crate::server_settings::counter(template_len, TEMPLATE_MAX)),
            )
            .child(separator())
            .child(
                div()
                    .child(header("icons/solar-sort-bold-duotone.svg", "forum.settings.defaultSort", "forum.settings.defaultSortDesc"))
                    .child(div().w(px(224.0)).child(sort)),
            )
            .child(separator())
            .child(
                div()
                    .child(header("icons/solar-archive-bold-duotone.svg", "forum.settings.autoArchive", "forum.settings.autoArchiveDesc"))
                    .child(div().w(px(224.0)).child(archive)),
            )
            .child(separator())
            .child(
                div()
                    .child(header("icons/solar-widget-bold-duotone.svg", "forum.settings.defaultLayout", "forum.settings.defaultLayoutDesc"))
                    .child(layouts),
            )
            .child(separator())
            .child(
                div()
                    .child(header("icons/solar-chart-bold-duotone.svg", "forum.settings.allowVoting", "forum.settings.allowVotingDesc"))
                    .child(voting_rows),
            )
            .child(separator())
            .child(
                div()
                    .child(header("icons/solar-chat-square-bold-duotone.svg", "forum.settings.general", "forum.settings.generalDescription"))
                    .child(toggle_row(
                        "cs-forum-qa",
                        tr("forum.settings.qaMode"),
                        tr("forum.settings.qaModeDesc"),
                        s.is_qa_mode,
                        cx.listener({
                            let on = s.is_qa_mode;
                            move |this, _, _, cx| {
                                if let Some(forum) = this.channel_settings.as_mut().and_then(|s| s.forum.settings.as_mut()) {
                                    forum.is_qa_mode = !on;
                                }
                                cx.notify();
                            }
                        }),
                    )),
            )
            .child(separator())
            .child(
                div()
                    .child(header("icons/solar-text-bold-duotone.svg", "forum.settings.titleLength", "forum.settings.titleLengthDesc"))
                    .child(titles),
            )
            .child(separator())
            .child(tags)
            .into_any_element()
    }

    /// The tags section (React `ForumTagsSettings`): title with the count, "create tag", require-tag, the tag chips.
    fn cs_forum_tags(&mut self, s: &ForumSettings, cx: &mut Context<Self>) -> AnyElement {
        let tr = crate::i18n::tr;
        let state = self.channel_settings.as_ref().expect("open");
        if !state.forum.tags_loaded {
            return div()
                .py(px(48.0))
                .flex()
                .justify_center()
                .child(crate::ui::spinner("cs-forum-tags-load", 24.0, Theme::text_muted()))
                .into_any_element();
        }
        let tags = state.forum.tags.clone();
        let mut chips = div().flex().flex_wrap().gap(px(8.0));
        for tag in &tags {
            let open = tag.clone();
            chips = chips.child(
                div()
                    .id(SharedString::from(format!("cs-forum-tag-{}", tag.id)))
                    .group(SharedString::from(format!("cs-forum-tag-{}", tag.id)))
                    .relative()
                    .cursor_pointer()
                    .child(crate::forum::tag_chip(&tag.name, &tag.color, &tag.emoji, false))
                    .child(
                        div()
                            .absolute()
                            .right(px(8.0))
                            .top(px(7.0))
                            .opacity(0.0)
                            .group_hover(SharedString::from(format!("cs-forum-tag-{}", tag.id)), |s| s.opacity(0.7))
                            .child(icon("icons/solar-pen-bold-duotone.svg", 12.0, Theme::text_muted())),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| this.cs_tag_open(Some(open.clone()), window, cx))),
            );
        }
        let can_create = tags.len() < TAG_LIMIT;
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div().flex_1().min_w_0().child(
                            crate::ui::SectionHeader::new(format!("{} ({}/{TAG_LIMIT})", tr("forum.tags.title"), tags.len()))
                                .icon("icons/solar-tag-bold-duotone.svg")
                                .description(tr("forum.tags.description"))
                                .element(),
                        ),
                    )
                    .child(
                        Button::new("cs-forum-tag-create", tr("forum.tags.createTag"))
                            .icon("icons/solar-add-circle-bold-duotone.svg")
                            .disabled(!can_create)
                            .on_click(cx.listener(|this, _, window, cx| this.cs_tag_open(None, window, cx))),
                    ),
            )
            .child(toggle_row(
                "cs-forum-require-tag",
                tr("forum.settings.requireTag"),
                tr("forum.settings.requireTagDesc"),
                s.require_tag,
                cx.listener({
                    let on = s.require_tag;
                    move |this, _, _, cx| {
                        if let Some(forum) = this.channel_settings.as_mut().and_then(|s| s.forum.settings.as_mut()) {
                            forum.require_tag = !on;
                        }
                        cx.notify();
                    }
                }),
            ))
            .child(if tags.is_empty() {
                div().text_size(px(14.0)).italic().text_color(Theme::text_muted()).child(tr("forum.tags.noTags")).into_any_element()
            } else {
                chips.into_any_element()
            })
            .into_any_element()
    }

    /// Opens the tag dialog for a new tag (`openNewTag`) or an existing one (`openEditTag`).
    fn cs_tag_open(&mut self, tag: Option<ForumTag>, window: &mut Window, cx: &mut Context<Self>) {
        let name = cx.new(|cx| {
            let mut input = TextInput::new(crate::i18n::tr("forum.tags.tagNamePlaceholder"), false, cx)
                .with_max_len(30)
                .with_text_size(14.0)
                .with_placeholder_alpha(1.0);
            if let Some(tag) = &tag {
                input.set_text(&tag.name, cx);
            }
            input
        });
        let hex = cx.new(|cx| {
            let mut input = TextInput::new("#6366f1", false, cx)
                .with_max_len(7)
                .with_char_filter(|c| c == '#' || c.is_ascii_hexdigit())
                .with_text_size(12.0)
                .with_placeholder_alpha(1.0);
            if let Some(tag) = &tag {
                input.set_text(&tag.color, cx);
            }
            input
        });
        cx.subscribe(&name, |_, _, _: &Edited, cx| cx.notify()).detach();
        cx.subscribe(&hex, |this, input, _: &Edited, cx| {
            let text = input.read(cx).text().to_lowercase();
            let text = if text.starts_with('#') || text.is_empty() { text } else { format!("#{text}") };
            if text.len() == 7 {
                if let Some(dialog) = this.channel_settings.as_mut().and_then(|s| s.forum.tag_dialog.as_mut()) {
                    dialog.color = text;
                }
            }
            cx.notify();
        })
        .detach();
        name.read(cx).focus(window);
        if let Some(state) = self.channel_settings.as_mut() {
            state.forum.tag_dialog = Some(TagDialog {
                editing: tag.as_ref().map(|tag| tag.id.clone()),
                name,
                hex,
                emoji: tag.as_ref().map(|tag| tag.emoji.clone()).unwrap_or_default(),
                color: tag.as_ref().map(|tag| tag.color.clone()).unwrap_or_default(),
                busy: false,
            });
        }
        cx.notify();
    }

    /// An emoji was picked in the tag dialog's picker.
    pub(crate) fn cs_tag_emoji_picked(&mut self, emoji: String, cx: &mut Context<Self>) {
        if let Some(dialog) = self.channel_settings.as_mut().and_then(|s| s.forum.tag_dialog.as_mut()) {
            dialog.emoji = emoji;
        }
        cx.notify();
    }

    /// Closes the tag dialog; false while it is saving.
    pub(crate) fn cs_tag_close(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(state) = self.channel_settings.as_mut() else { return false };
        match state.forum.tag_dialog.as_ref() {
            Some(dialog) if dialog.busy => true,
            Some(_) => {
                state.forum.tag_dialog = None;
                if self.message_ui.emoji_picker.as_ref().is_some_and(|p| matches!(p.source, crate::chat::emoji_picker::Source::ForumTag)) {
                    self.message_ui.emoji_picker = None;
                }
                cx.notify();
                true
            }
            None => false,
        }
    }

    /// `handleCreateTag` / `handleUpdateTag`.
    fn cs_tag_save(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.channel_settings.as_mut() else { return };
        let (guild, channel) = (state.guild_id.clone(), state.channel_id.clone());
        let Some(dialog) = state.forum.tag_dialog.as_mut().filter(|dialog| !dialog.busy) else { return };
        let name = dialog.name.read(cx).text().to_owned();
        if name.trim().is_empty() {
            return;
        }
        dialog.busy = true;
        let (editing, emoji, color) = (dialog.editing.clone(), dialog.emoji.clone(), dialog.color.clone());
        cx.notify();
        let task = cx.background_spawn(async move {
            let api = crate::app_api::AppApi::for_session(session, 0)?;
            match editing {
                Some(id) => {
                    let payload = UpdateForumTagPayload {
                        name: Some(name),
                        emoji: Some(emoji).filter(|emoji| !emoji.is_empty()),
                        color: Some(color).filter(|color| !color.is_empty()),
                        ..Default::default()
                    };
                    crate::rest::forum::update_forum_tag(&api, &guild, &channel, &id, &payload)
                }
                None => {
                    let payload = CreateForumTagPayload { name, emoji: Some(emoji), color: Some(color), ..Default::default() };
                    crate::rest::forum::create_forum_tag(&api, &guild, &channel, &payload)
                }
            }
        });
        let target = (state.guild_id.clone(), state.channel_id.clone());
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(state) = this.channel_settings.as_mut().filter(|s| (&s.guild_id, &s.channel_id) == (&target.0, &target.1)) else { return };
                match result {
                    Ok(tag) => {
                        match state.forum.tags.iter_mut().find(|known| known.id == tag.id) {
                            Some(known) => *known = tag,
                            None => state.forum.tags.push(tag),
                        }
                        state.forum.tag_dialog = None;
                    }
                    // the error is reported by the shared API feedback; the dialog stays open
                    Err(_) => {
                        if let Some(dialog) = state.forum.tag_dialog.as_mut() {
                            dialog.busy = false;
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// `handleDeleteTag`: the dialog closes at once, the chip leaves when the server agrees.
    fn cs_tag_delete(&mut self, tag_id: String, cx: &mut Context<Self>) {
        let Some(session) = self.data().map(|data| data.session.clone()) else { return };
        let Some(state) = self.channel_settings.as_mut() else { return };
        let (guild, channel) = (state.guild_id.clone(), state.channel_id.clone());
        state.forum.tag_dialog = None;
        cx.notify();
        let id = tag_id.clone();
        let task = cx.background_spawn({
            let (guild, channel) = (guild.clone(), channel.clone());
            async move {
                let api = crate::app_api::AppApi::for_session(session, 0)?;
                crate::rest::forum::delete_forum_tag(&api, &guild, &channel, &id)
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let Some(state) = this.channel_settings.as_mut().filter(|s| (&s.guild_id, &s.channel_id) == (&guild, &channel)) else { return };
                if result.is_ok() {
                    state.forum.tags.retain(|tag| tag.id != tag_id);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The tag dialog (React `Dialog` of `ForumTagsSettings`).
    pub(super) fn cs_forum_tag_dialog(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tr = crate::i18n::tr;
        let dialog = self.channel_settings.as_ref()?.forum.tag_dialog.as_ref()?;
        let (editing, busy, emoji, color) = (dialog.editing.clone(), dialog.busy, dialog.emoji.clone(), dialog.color.clone());
        let (name_input, hex_input) = (dialog.name.clone(), dialog.hex.clone());
        let name = name_input.read(cx).text().to_owned();
        let valid = !name.trim().is_empty();

        let emoji_button = div()
            .id("cs-tag-emoji")
            .size(px(40.0))
            .flex_none()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .border_r_1()
            .border_color(Theme::border_subtle())
            .hover(|s| s.bg(alpha(Theme::surface_inset(), 0.5)))
            .child(crate::ui::anchor::probe("cs-tag-emoji"))
            .child(if emoji.is_empty() {
                icon("icons/solar-emoji-funny-circle-bold.svg", 20.0, Theme::text_muted()).into_any_element()
            } else {
                div().text_size(px(18.0)).child(SharedString::from(emoji.clone())).into_any_element()
            })
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(anchor) = crate::ui::anchor::bounds("cs-tag-emoji") {
                    this.open_tag_emoji_picker(anchor, cx);
                }
            }));
        let name_field = div()
            .flex()
            .items_center()
            .rounded(px(12.0))
            .bg(alpha(Theme::surface_inset(), 0.4))
            .border_1()
            .border_color(Theme::border_subtle())
            .overflow_hidden()
            .child(emoji_button)
            .child(div().flex_1().min_w_0().px(px(12.0)).child(name_input));

        let ring = |selected: bool| {
            move |d: gpui::Stateful<gpui::Div>| if selected { d.border_2().border_color(alpha(tw::white(), 0.5)) } else { d }
        };
        let mut swatches = div().flex().flex_wrap().items_center().gap(px(8.0));
        // "no colour"
        swatches = swatches.child(
            ring(color.is_empty())(
                div()
                    .id("cs-tag-color-none")
                    .size(px(24.0))
                    .rounded_full()
                    .border_1()
                    .border_color(Theme::border_default())
                    .bg(alpha(Theme::surface_inset(), 0.5))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(icon("icons/solar-forbidden-circle-linear.svg", 14.0, Theme::text_muted())),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                let input = this.channel_settings.as_mut().and_then(|s| s.forum.tag_dialog.as_mut()).map(|dialog| {
                    dialog.color.clear();
                    dialog.hex.clone()
                });
                if let Some(input) = input {
                    input.update(cx, |input, cx| input.set_text("", cx));
                }
                cx.notify();
            })),
        );
        for preset in PRESET_COLORS {
            let selected = color == preset;
            swatches = swatches.child(
                ring(selected)(
                    div()
                        .id(SharedString::from(format!("cs-tag-color-{preset}")))
                        .size(px(24.0))
                        .rounded_full()
                        .bg(crate::forum::parse_hex(preset).unwrap_or(gpui::rgb(0x6366f1)))
                        .cursor_pointer(),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let input = this.channel_settings.as_mut().and_then(|s| s.forum.tag_dialog.as_mut()).map(|dialog| {
                        dialog.color = preset.to_owned();
                        dialog.hex.clone()
                    });
                    if let Some(input) = input {
                        input.update(cx, |input, cx| input.set_text(preset, cx));
                    }
                    cx.notify();
                })),
            );
        }
        // the custom colour (React's native colour input)
        let custom = !color.is_empty() && !PRESET_COLORS.contains(&color.as_str());
        let hex_row = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .size(px(24.0))
                    .rounded_full()
                    .border_1()
                    .border_color(Theme::border_default())
                    .when(custom, |d| d.border_2().border_color(alpha(tw::white(), 0.5)))
                    .bg(crate::forum::parse_hex(&color).unwrap_or(alpha(Theme::surface_inset(), 0.5))),
            )
            .child(
                div()
                    .w(px(96.0))
                    .h(px(32.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .rounded(px(10.0))
                    .bg(alpha(Theme::surface_overlay(), 0.5))
                    .border_1()
                    .border_color(Theme::border_subtle())
                    .text_color(Theme::text_primary())
                    .child(div().flex_1().min_w_0().child(hex_input)),
            );

        let label = |key: &'static str| div().mb(px(6.0)).text_size(px(12.0)).text_color(Theme::text_muted()).child(tr(key));
        let mut body = div()
            .px(px(16.0))
            .py(px(16.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(div().child(label("forum.tags.tagName")).child(name_field))
            .child(div().child(label("forum.tags.color")).child(swatches).child(div().mt(px(10.0)).child(hex_row)));
        if valid {
            body = body.child(
                div().pt(px(8.0)).child(label("forum.tags.preview")).child(crate::forum::tag_chip(&name, &color, &emoji, false)),
            );
        }

        let primary = div()
            .id("cs-tag-save")
            .flex_1()
            .h(px(40.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.0))
            .bg(Theme::accent_primary())
            .text_color(Theme::on_accent_button())
            .text_size(px(14.0))
            .font(crate::theme::inter(FontWeight::SEMIBOLD))
            .child(tr(if editing.is_some() { "common.save" } else { "forum.tags.createTag" }));
        let primary = if valid && !busy {
            primary.cursor_pointer().hover(|s| s.bg(alpha(Theme::accent_primary(), 0.9))).on_click(cx.listener(|this, _, _, cx| this.cs_tag_save(cx)))
        } else {
            primary.opacity(0.5).cursor_not_allowed()
        };
        let secondary = match editing.clone() {
            Some(id) => div()
                .id("cs-tag-delete")
                .flex_1()
                .h(px(40.0))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .rounded(px(12.0))
                .bg(alpha(tw::red_500(), 0.1))
                .text_color(tw::red_400())
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .child(icon("icons/solar-trash-bin-trash-bold-duotone.svg", 14.0, tw::red_400()))
                .child(tr("common.delete"))
                .cursor_pointer()
                .hover(|s| s.bg(alpha(tw::red_500(), 0.2)))
                .on_click(cx.listener(move |this, _, _, cx| this.cs_tag_delete(id.clone(), cx))),
            None => div()
                .id("cs-tag-cancel")
                .flex_1()
                .h(px(40.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.0))
                .bg(alpha(Theme::surface_inset(), 0.4))
                .text_color(Theme::text_secondary())
                .text_size(px(14.0))
                .font(crate::theme::inter(FontWeight::MEDIUM))
                .child(tr("common.cancel"))
                .cursor_pointer()
                .hover(|s| s.bg(Theme::interactive_muted()))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cs_tag_close(cx);
                })),
        };
        let close = cx.entity();
        Some(
            Dialog::new("cs-forum-tag-dialog")
                .priority(210)
                .max_width(384.0)
                .on_dismiss(move |_, cx| {
                    close.update(cx, |this, cx| {
                        this.cs_tag_close(cx);
                    })
                })
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(16.0))
                        .border_b_1()
                        .border_color(Theme::border_subtle())
                        .child(
                            div()
                                .text_size(px(18.0))
                                .font(crate::theme::inter(FontWeight::SEMIBOLD))
                                .text_color(Theme::text_primary())
                                .child(tr(if editing.is_some() { "forum.tags.editTag" } else { "forum.tags.createTag" })),
                        )
                        .child(div().text_size(px(14.0)).text_color(Theme::text_muted()).child(tr("forum.tags.description"))),
                )
                .child(body)
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(12.0))
                        .border_t_1()
                        .border_color(Theme::border_subtle())
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(secondary)
                        .child(primary),
                )
                .into_any_element(),
        )
    }
}

fn sort_value(order: &ItemSortOrder) -> &'static str {
    match order {
        ItemSortOrder::CreationDate => "creation_date",
        ItemSortOrder::MostVotes => "most_votes",
        ItemSortOrder::MostReplies => "most_replies",
        _ => "latest_activity",
    }
}

/// `LayoutPreview`: a miniature of the list or gallery layout.
fn layout_preview(gallery: bool) -> AnyElement {
    let bar = |w: f32, a: f32| div().h(px(6.0)).w(relative(w)).rounded_full().bg(alpha(Theme::surface_inset(), a));
    let frame = div()
        .size_full()
        .rounded(px(10.0))
        .bg(Theme::surface_base())
        .border_1()
        .border_color(Theme::border_default())
        .overflow_hidden()
        .p(px(8.0));
    if gallery {
        let card = || {
            div()
                .flex_1()
                .rounded(px(6.0))
                .bg(alpha(Theme::surface_overlay(), 0.3))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(div().h(relative(0.6)).bg(alpha(Theme::surface_inset(), 0.3)))
                .child(div().p(px(6.0)).flex().flex_col().gap(px(4.0)).child(bar(0.75, 0.5)).child(bar(0.5, 0.3)))
        };
        frame
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(div().flex_1().flex().gap(px(6.0)).child(card()).child(card()))
            .child(div().flex_1().flex().gap(px(6.0)).child(card()).child(card()))
            .into_any_element()
    } else {
        let mut list = frame.flex().flex_col().gap(px(6.0));
        for _ in 0..4 {
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(6.0))
                    .bg(alpha(Theme::surface_overlay(), 0.3))
                    .child(div().size(px(8.0)).flex_none().rounded_full().bg(alpha(Theme::surface_inset(), 0.6)))
                    .child(div().flex_1().flex().flex_col().gap(px(4.0)).child(bar(0.75, 0.5)).child(bar(0.5, 0.3))),
            );
        }
        list.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guidelines_compare_without_carriage_returns_or_trailing_newlines() {
        assert_eq!(normalize_guidelines("a\r\nb\n\n"), "a\nb");
        assert_eq!(normalize_guidelines(""), "");
    }
}
