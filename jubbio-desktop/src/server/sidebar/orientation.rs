use super::*;
use crate::rest::onboarding::{
    self, OnboardingData, OnboardingTaskCompletion, RecordOnboardingActivityActivity,
    RecordOnboardingActivityActivityKind, RespondOnboardingData,
};
use crate::server::{CHANNEL_ROW, CHANNEL_ROW_HORIZONTAL_PADDING, CHANNEL_ROW_RADIUS, CHANNEL_TILE};
use crate::ui::Switch;

mod channels_page;
mod guide_page;

pub(crate) struct OrientationPanel {
    pub guide: bool,
    browse: bool,
    data: Fetch<OnboardingData>,
    answers: std::collections::HashMap<String, Vec<String>>,
    selected: HashSet<String>,
    hidden: HashSet<String>,
    scroll: ScrollHandle,
    search: Entity<crate::input::TextInput>,
    saving: bool,
    request: u64,
    /// Who welcomes new members in the guide: (name, avatar).
    author: Option<(String, Option<String>)>,
    banner_closed: bool,
    save_token: u64,
}

impl HomeView {
    pub(crate) fn sidebar_shortcut(
        key: &'static str, icon: &'static str, active: bool,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(key)
            .flex()
            .items_center()
            .gap(px(12.0))
            .relative()
            .flex_none()
            .h(px(CHANNEL_ROW))
            .px(px(CHANNEL_ROW_HORIZONTAL_PADDING))
            .py(px(4.0))
            .rounded(px(CHANNEL_ROW_RADIUS))
            .cursor_pointer()
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(if active {
                Theme::text_primary()
            } else {
                Theme::text_tertiary()
            })
            .when(active, |el| el.bg(alpha(Theme::surface_overlay(), 0.8)))
            .when(active, |el| {
                el.child(crate::ui::raised_edge(CHANNEL_ROW_RADIUS).active())
            })
            .when(!active, |el| {
                el.hover(|s| {
                    s.bg(alpha(Theme::surface_overlay(), 0.5))
                        .text_color(Theme::text_secondary())
                })
            })
            .child(
                div()
                    .size(px(CHANNEL_TILE))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_sm()
                    .bg(alpha(Theme::surface_inset(), 0.5))
                    .child(crate::ui::icon(icon, 16.0, Theme::text_tertiary())),
            )
            .child(div().flex_1().min_w_0().truncate().child(tr(key)))
    }

    pub(super) fn sidebar_orientation_links(&self, guild: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let summary = self.stores.onboarding.get(guild);
        let enabled = summary.is_some_and(|summary| summary["enabled"] == true);
        if !enabled && !self.resolved_guild_access(guild).has(MANAGE_GUILD) {
            return None;
        }
        let guide_enabled = enabled && summary.is_some_and(|summary| summary["guide_enabled"] == true);
        let state = self.server.as_ref()?;
        let mut links = div().mx(px(12.0)).mt(px(2.0)).flex().flex_col().gap(px(2.0));
        for (guide, key, icon) in [
            (true, "orientation.guide", "icons/solar-book-bookmark-bold-duotone.svg"),
            (false, "orientation.title", "icons/solar-compass-bold-duotone.svg"),
        ] {
            if guide && !guide_enabled {
                continue;
            }
            let active = state.orientation.as_ref().is_some_and(|panel| panel.guide == guide);
            let progress = self
                .stores
                .onboarding_details
                .get(guild)
                .filter(|data| guide && !data.config.guide.tasks.is_empty())
                .map(|data| {
                    let complete = data
                        .config
                        .guide
                        .tasks
                        .iter()
                        .filter(|task| data.state.completed_task_ids.contains(&task.id))
                        .count();
                    format!("{complete}/{}", data.config.guide.tasks.len())
                });
            links = links.child(
                Self::sidebar_shortcut(key, icon, active)
                    .when_some(progress, |el, text| {
                        el.child(div().text_size(px(11.0)).font(crate::theme::tabular(crate::theme::inter(FontWeight::NORMAL))).text_color(Theme::text_muted()).child(text))
                    })
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| this.open_sidebar_orientation(guide, true, cx))),
            );
        }
        Some(links.into_any_element())
    }

    pub(crate) fn open_orientation_target(&mut self, guide: bool, browse: bool, cx: &mut Context<Self>) {
        // Channels and onboarding questions share the same route. A shortcut
        // can switch tabs without discarding an in-progress selection.
        if !guide {
            if let Some(panel) = self.server.as_mut().and_then(|s| s.orientation.as_mut())
                .filter(|p| !p.guide && !matches!(p.data, Fetch::Failed(_))) {
                if !panel.saving {
                    panel.browse = browse || matches!(&panel.data, Fetch::Ready(data) if !data.config.enabled);
                    cx.notify();
                }
                return;
            }
        }
        self.open_orientation_at(guide, true, browse, cx);
    }

    pub(crate) fn open_sidebar_orientation(&mut self, guide: bool, record: bool, cx: &mut Context<Self>) {
        self.open_orientation_at(guide, record, false, cx);
    }

    fn open_orientation_at(&mut self, guide: bool, record: bool, browse: bool, cx: &mut Context<Self>) {
        let Some(guild) = self.channel_sidebar_guild() else {
            return;
        };
        if record {
            if self
                .server
                .as_ref()
                .and_then(|s| s.orientation.as_ref())
                .is_some_and(|panel| panel.guide == guide && !matches!(panel.data, Fetch::Failed(_)))
            {
                return;
            }
            self.nav
                .record(crate::navigation::Route::GuildOrientation(guild.clone(), guide));
        }
        let search = cx.new(|cx| crate::input::TextInput::new(tr("orientation.search"), false, cx));
        cx.subscribe(&search, |_, _, _: &crate::input::Edited, cx| cx.notify())
            .detach();
        let request = crate::navigation::next_request_epoch();
        let Some(state) = self.server.as_mut() else { return };
        state.orientation = Some(OrientationPanel {
            guide,
            browse,
            data: Fetch::Loading,
            answers: Default::default(),
            selected: Default::default(),
            hidden: Default::default(),
            scroll: ScrollHandle::new(),
            search,
            saving: false,
            request,
            author: None,
            banner_closed: false,
            save_token: 0,
        });
        self.open_menu = None;
        crate::video::hide_stream();
        cx.notify();
        let response_guild = guild.clone();
        let response_guild2 = guild.clone();
        self.run_in_background(
            move |api| onboarding::get_onboarding(&api, &guild),
            move |this, result, cx| {
                let Some(panel) = this
                    .server
                    .as_mut()
                    .and_then(|s| s.orientation.as_mut())
                    .filter(|panel| panel.request == request)
                else {
                    return;
                };
                let mut fetch_author: Option<(String, String)> = None;
                panel.data = match result {
                    Ok(data) => {
                        this.stores.onboarding_details.insert(response_guild, data.clone());
                        panel.answers = data.state.answers.clone();
                        panel.selected = data
                            .state
                            .custom_channel_ids
                            .as_ref()
                            .unwrap_or(&data.state.channel_ids)
                            .iter()
                            .cloned()
                            .collect();
                        panel.hidden = data.state.hidden_channel_ids.iter().flatten().cloned().collect();
                        panel.browse = panel.browse || !data.config.enabled;
                        let welcome_author = data.config.guide.welcome_author_id.clone();
                        if !welcome_author.is_empty() && data.config.guide.enabled {
                            fetch_author = Some((response_guild2.clone(), welcome_author));
                        }
                        Fetch::Ready(data)
                    }
                    Err(error) => Fetch::Failed(error.message),
                };
                if let Some((load_guild, welcome_author)) = fetch_author {
                    let author_request = request;
                    this.run_in_background(
                        move |api| crate::rest::guilds::get_guild_member_detail(&api, &load_guild, &welcome_author, None),
                        move |this, result, cx| {
                            if let (Ok(member), Some(panel)) = (
                                result,
                                this.server.as_mut().and_then(|s| s.orientation.as_mut()).filter(|panel| panel.request == author_request),
                            ) {
                                panel.author = Some((member.display_name.filter(|n| !n.is_empty()).unwrap_or(member.username), member.avatar_url));
                                cx.notify();
                            }
                        },
                        cx,
                    );
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn record_sidebar_onboarding_activity(
        &mut self,
        guild: String,
        channel: &str,
        message_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(data) = self.stores.onboarding_details.get(&guild) else {
            return;
        };
        let completion = if message_id.is_some() {
            OnboardingTaskCompletion::Message
        } else {
            OnboardingTaskCompletion::Visit
        };
        if !data.config.enabled
            || !data.config.guide.enabled
            || !data.config.guide.tasks.iter().any(|task| {
                task.channel_id == channel
                    && !data.state.completed_task_ids.contains(&task.id)
                    && task.completion.as_ref().unwrap_or(&OnboardingTaskCompletion::Visit) == &completion
            })
        {
            return;
        }
        let activity = RecordOnboardingActivityActivity {
            kind: if message_id.is_some() {
                RecordOnboardingActivityActivityKind::Message
            } else {
                RecordOnboardingActivityActivityKind::Visit
            },
            channel_id: channel.to_owned(),
            message_id,
        };
        let target = guild.clone();
        self.run_in_background(
            move |api| onboarding::record_onboarding_activity(&api, &target, &activity),
            move |this, result, cx| {
                if let Ok(row) = result {
                    if let Some(data) = this.stores.onboarding_details.get_mut(&guild) {
                        if row.state.revision >= data.state.revision {
                            data.state = row.state;
                        }
                    }
                    cx.notify();
                }
            },
            cx,
        );
    }

    pub(in crate::server) fn sidebar_orientation_page(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let state = self.server.as_ref()?;
        let panel = state.orientation.as_ref()?;
        let guide = panel.guide;
        let scroll = panel.scroll.clone();
        let guild = self.data()?.guilds.get(state.guild)?.clone();
        if !guide {
            if let Fetch::Ready(data) = &panel.data {
                let data = data.clone();
                let categories = match &state.channels {
                    Fetch::Ready(categories) => categories.clone(),
                    _ => Vec::new(),
                };
                let guild_id = guild.id.clone();
                return Some(self.member_channels_page(&guild_id, &data, categories, cx));
            }
        }
        if guide {
            if let Fetch::Ready(data) = &panel.data {
                if data.config.enabled && data.config.guide.enabled {
                    let data = data.clone();
                    let author = panel.author.clone();
                    let channels = match &state.channels {
                        Fetch::Ready(categories) => categories.iter().flat_map(|category| category.channels.clone()).collect::<Vec<_>>(),
                        _ => Vec::new(),
                    };
                    return Some(self.member_guide_page(&guild, &data, channels, author, scroll, cx));
                }
            }
        }
        let mut body = div()
            .id("guild-orientation-content")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .px(px(24.0))
            .py(px(20.0))
            .flex()
            .flex_col()
            .gap(px(16.0));
        let mut footer = None;
        match &panel.data {
            Fetch::Loading => {
                body = body.child(
                    div()
                        .text_sm()
                        .text_color(Theme::text_muted())
                        .child(tr("common.loading")),
                );
            }
            Fetch::Failed(error) => {
                body = body
                    .child(div().text_sm().text_color(Theme::text_muted()).child(error.clone()))
                    .child(
                        crate::ui::dialog::DialogButton::new("retry", tr("orientation.retry")).on_click(
                            cx.listener(move |this, _, _, cx| this.open_sidebar_orientation(guide, false, cx)),
                        ),
                    );
            }
            Fetch::Ready(data) if guide => {
                if !data.config.enabled || !data.config.guide.enabled {
                    body = body.child(
                        div()
                            .text_sm()
                            .text_color(Theme::text_muted())
                            .child(tr("orientation.guideUnavailable")),
                    );
                } else {
                    let config = data.config.guide.clone();
                    let completed = data.state.completed_task_ids.clone();
                    let banner = config
                        .banner_url
                        .as_deref()
                        .or(guild.banner_url.as_deref())
                        .and_then(|url| self.images.get_cover(url, 920, 260, cx));
                    let hero = div()
                        .relative()
                        .h(px(200.0))
                        .flex_none()
                        .rounded(px(12.0))
                        .overflow_hidden()
                        .bg(gpui::linear_gradient(
                            135.0,
                            gpui::linear_color_stop(alpha(Theme::accent_primary(), 0.30), 0.0),
                            gpui::linear_color_stop(Theme::surface_raised(), 1.0),
                        ))
                        .when_some(banner, |el, image| {
                            el.child(
                                gpui::img(image)
                                    .absolute()
                                    .inset_0()
                                    .size_full()
                                    .object_fit(gpui::ObjectFit::Cover)
                                    .rounded(px(12.0)),
                            )
                        })
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .flex_col()
                                .justify_end()
                                .gap(px(6.0))
                                .p(px(20.0))
                                .bg(gpui::linear_gradient(
                                    180.0,
                                    gpui::linear_color_stop(alpha(Theme::surface_base(), 0.0), 0.0),
                                    gpui::linear_color_stop(alpha(Theme::surface_base(), 0.85), 1.0),
                                ))
                                .child(div().text_2xl().font_weight(FontWeight::BOLD).child(guild.name))
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(Theme::text_secondary())
                                        .child(tr("orientation.guideIntro")),
                                ),
                        );
                    body = body.child(hero);
                    if !config.welcome.is_empty() {
                        body = body.child(
                            orientation_card()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(tr("orientation.welcome")))
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(Theme::text_secondary())
                                        .child(config.welcome),
                                ),
                        );
                    }
                    for task in config.tasks {
                        let done = completed.contains(&task.id);
                        body = body.child(self.orientation_channel_card(
                            task.channel_id,
                            task.title,
                            task.description,
                            done,
                            cx,
                        ));
                    }
                    for resource in config.resources {
                        body = body.child(self.orientation_channel_card(
                            resource.channel_id,
                            resource.title,
                            resource.description,
                            false,
                            cx,
                        ));
                    }
                }
            }
            Fetch::Ready(data) => {
                let saving = panel.saving;
                let enabled = data.config.enabled;
                let browse = panel.browse || !enabled;
                if enabled {
                    let mut tabs = div().flex().gap(px(8.0));
                    for (target, key) in [(false, "orientation.overviewTab"), (true, "orientation.browse")] {
                        tabs = tabs.child(
                            div()
                                .id(key)
                                .rounded(px(8.0))
                                .px(px(12.0))
                                .py(px(8.0))
                                .text_sm()
                                .cursor_pointer()
                                .when(browse == target, |el| el.bg(Theme::interactive_active()))
                                .hover(|s| s.bg(Theme::interactive_hover()))
                                .child(tr(key))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(panel) = this.server.as_mut().and_then(|s| s.orientation.as_mut()) {
                                        panel.browse = target;
                                        panel.scroll.set_offset(gpui::point(px(0.0), px(0.0)));
                                        cx.notify();
                                    }
                                })),
                        );
                    }
                    body = body.child(tabs);
                }
                if browse {
                    let search = panel.search.read(cx).text().trim().to_lowercase();
                    body = body.child(crate::ui::Field::new("orientation-search", &panel.search));
                    if let Fetch::Ready(categories) = &state.channels {
                        for category in categories {
                            let mut list = div().flex().flex_col().gap(px(4.0));
                            let mut count = 0;
                            for channel in &category.channels {
                                if !channel.name.to_lowercase().contains(&search) {
                                    continue;
                                }
                                count += 1;
                                let resource = data.config.guide.enabled
                                    && data.config.guide.resource_channel_ids.contains(&channel.id);
                                let option_channel = data.config.prompts.iter().any(|prompt| {
                                    prompt.options.iter().any(|option| {
                                        panel
                                            .answers
                                            .get(&prompt.id)
                                            .is_some_and(|answers| answers.contains(&option.id))
                                            && option.channel_ids.contains(&channel.id)
                                    })
                                });
                                let visible = !panel.hidden.contains(&channel.id)
                                    && (!enabled
                                        || panel.selected.contains(&channel.id)
                                        || data.config.default_channel_ids.contains(&channel.id)
                                        || option_channel);
                                let id = channel.id.clone();
                                let label = self.orientation_channel_card(
                                    channel.id.clone(),
                                    channel.name.clone(),
                                    if resource {
                                        tr("orientation.resourcePageLabel").to_owned()
                                    } else {
                                        channel.topic.clone().unwrap_or_default()
                                    },
                                    false,
                                    cx,
                                );
                                list = list.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(div().flex_1().min_w_0().child(label))
                                        .when(!resource, |el| {
                                            el.child(
                                                Switch::new(SharedString::from(format!("follow-{id}")), visible)
                                                    .disabled(saving)
                                                    .on_toggle(cx.listener(move |this, _, _, cx| {
                                                        let Some(panel) =
                                                            this.server.as_mut().and_then(|s| s.orientation.as_mut())
                                                        else {
                                                            return;
                                                        };
                                                        if visible {
                                                            panel.hidden.insert(id.clone());
                                                            panel.selected.remove(&id);
                                                        } else {
                                                            panel.hidden.remove(&id);
                                                            panel.selected.insert(id.clone());
                                                        }
                                                        cx.notify();
                                                    })),
                                            )
                                        }),
                                );
                            }
                            if count != 0 {
                                body = body.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .when(category.category_id != "0", |el| {
                                            el.child(
                                                div()
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child(category.category_name.clone()),
                                            )
                                        })
                                        .child(list),
                                );
                            }
                        }
                    }
                } else {
                    for prompt in &data.config.prompts {
                        let mut options = orientation_card()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(prompt.title.clone()));
                        for option in &prompt.options {
                            let selected = panel
                                .answers
                                .get(&prompt.id)
                                .is_some_and(|answers| answers.contains(&option.id));
                            let (prompt_id, option_id, single) =
                                (prompt.id.clone(), option.id.clone(), prompt.single_select);
                            options = options.child(
                                div()
                                    .id(SharedString::from(format!("{prompt_id}-{option_id}")))
                                    .rounded(px(8.0))
                                    .px(px(10.0))
                                    .py(px(8.0))
                                    .text_sm()
                                    .cursor_pointer()
                                    .bg(if selected {
                                        alpha(Theme::accent_primary(), 0.15)
                                    } else {
                                        Theme::surface_inset()
                                    })
                                    .hover(|s| s.bg(Theme::interactive_hover()))
                                    .child(if option.emoji.is_empty() {
                                        option.title.clone()
                                    } else {
                                        format!("{} {}", option.emoji, option.title)
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let Some(panel) = this
                                            .server
                                            .as_mut()
                                            .and_then(|s| s.orientation.as_mut())
                                            .filter(|panel| !panel.saving)
                                        else {
                                            return;
                                        };
                                        let answers = panel.answers.entry(prompt_id.clone()).or_default();
                                        if selected {
                                            answers.retain(|answer| answer != &option_id);
                                        } else {
                                            if single {
                                                answers.clear();
                                            }
                                            answers.push(option_id.clone());
                                        }
                                        cx.notify();
                                    })),
                            );
                        }
                        body = body.child(options);
                    }
                }
                let incomplete = data
                    .config
                    .prompts
                    .iter()
                    .any(|prompt| prompt.required && panel.answers.get(&prompt.id).is_none_or(Vec::is_empty));
                footer = Some(
                    crate::ui::dialog::dialog_footer().justify_end().child(
                        crate::ui::dialog::DialogButton::new("save-orientation", tr("orientation.save"))
                            .primary()
                            .disabled(saving || enabled && incomplete)
                            .on_click(cx.listener(|this, _, _, cx| this.save_sidebar_orientation(cx))),
                    ),
                );
            }
        }
        Some(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .relative()
                .text_color(Theme::text_primary())
                .child(
                    div()
                        .flex_none()
                        .h(px(52.0))
                        .px(px(24.0))
                        .flex()
                        .items_center()
                        .border_b_1()
                        .border_color(Theme::border_subtle())
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tr(if guide {
                            "orientation.guide"
                        } else {
                            "orientation.title"
                        })),
                )
                .child(body)
                .child(crate::ui::scrollbar::div_scrollbar("orientation-page-scroll", &scroll))
                .children(footer)
                .into_any_element(),
        )
    }

    fn orientation_channel_card(
        &self,
        id: String,
        title: String,
        description: String,
        done: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        orientation_card()
            .id(SharedString::from(format!("orientation-channel-{id}-{title}")))
            .cursor_pointer()
            .hover(|s| s.bg(Theme::interactive_hover()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(crate::ui::icon(
                        if done { CHECK } else { "icons/lucide-hash.svg" },
                        16.0,
                        Theme::accent_primary_text(),
                    ))
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    ),
            )
            .when(!description.is_empty(), |el| {
                el.child(div().text_xs().text_color(Theme::text_tertiary()).child(description))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.open_orientation_channel(&id, cx)))
    }

    fn open_orientation_channel(&mut self, id: &str, cx: &mut Context<Self>) {
        let row = self.server.as_ref().and_then(|state| match &state.channels {
            Fetch::Ready(categories) => categories
                .iter()
                .flat_map(|category| &category.channels)
                .find(|ch| ch.id == id)
                .cloned(),
            _ => None,
        });
        let Some(row) = row else { return };
        match row.channel_type.as_str() {
            "url" => self.request_channel_url(row.id, cx),
            "forum" => self.open_forum_channel_by_user(row.id, cx),
            "voice" | "stage" => {
                if let Some(guild) = self.channel_sidebar_guild() {
                    self.sidebar_join_voice(guild, row.id.clone(), row.name, cx);
                    self.open_channel_by_user(row.id, cx);
                }
            }
            _ => self.open_channel_by_user(row.id, cx),
        }
    }

    fn save_sidebar_orientation(&mut self, cx: &mut Context<Self>) {
        let Some(guild) = self.channel_sidebar_guild() else {
            return;
        };
        let Some(panel) = self
            .server
            .as_mut()
            .and_then(|s| s.orientation.as_mut())
            .filter(|p| !p.saving)
        else {
            return;
        };
        let Fetch::Ready(data) = &panel.data else { return };
        let enabled = data.config.enabled;
        let request = panel.request;
        let hidden: Vec<_> = panel.hidden.iter().cloned().collect();
        let payload = RespondOnboardingData {
            hidden_channel_ids: Some(hidden.clone()),
            member_revision: data.state.revision,
            version: data.version,
            answers: panel.answers.clone(),
            channel_ids: panel.selected.iter().cloned().collect(),
            completed_task_ids: data.state.completed_task_ids.clone(),
            complete: false,
        };
        let target = guild.clone();
        panel.saving = true;
        cx.notify();
        self.run_in_background(
            move |api| {
                if enabled {
                    onboarding::respond_onboarding(&api, &target, &payload).map(|row| row.state)
                } else {
                    onboarding::save_channel_prefs(&api, &target, &hidden).map(|row| onboarding::OnboardingState {
                        hidden_channel_ids: Some(row.hidden_channel_ids),
                        ..Default::default()
                    })
                }
            },
            move |this, result, cx| {
                if let Ok(row) = &result {
                    let summary = this
                        .stores
                        .onboarding
                        .entry(guild.clone())
                        .or_insert_with(|| serde_json::json!({}));
                    summary["hidden_channel_ids"] = serde_json::json!(row.hidden_channel_ids);
                    if enabled {
                        summary["enabled"] = Value::Bool(true);
                        summary["channel_ids"] = serde_json::json!(row.channel_ids);
                        summary["customized"] = serde_json::json!(row.customized);
                        summary["completed_at"] = serde_json::json!(row.completed_at);
                        this.channel_sync.mark_stale(&guild);
                        if let Some(index) = this
                            .server
                            .as_ref()
                            .map(|state| state.guild)
                            .filter(|_| this.channel_sidebar_guild().as_deref() == Some(guild.as_str()))
                        {
                            this.show_guild_channels(
                                index,
                                crate::guild_channels::Trigger::Event { revalidate: true },
                                cx,
                            );
                        }
                    }
                }
                if let Some(panel) = this
                    .server
                    .as_mut()
                    .and_then(|s| s.orientation.as_mut())
                    .filter(|panel| panel.request == request)
                {
                    panel.saving = false;
                    if let (Fetch::Ready(data), Ok(row)) = (&mut panel.data, result) {
                        panel.hidden = row.hidden_channel_ids.iter().flatten().cloned().collect();
                        if enabled {
                            panel.answers = row.answers.clone();
                            panel.selected = row
                                .custom_channel_ids
                                .as_ref()
                                .unwrap_or(&row.channel_ids)
                                .iter()
                                .cloned()
                                .collect();
                            data.state = row;
                        }
                    }
                }
                cx.notify();
            },
            cx,
        );
    }
}

fn orientation_card() -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .rounded(px(10.0))
        .border_1()
        .border_color(Theme::border_subtle())
        .bg(Theme::surface_raised())
        .p(px(12.0))
}
