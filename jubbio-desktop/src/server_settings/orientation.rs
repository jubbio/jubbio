//! Server onboarding editor, compared with React OnboardingEditor and setupValidation.
use super::*;
use crate::rest::onboarding::{self as api, *};
use crate::ui::{Select, Switch};
mod art;
mod assets;
mod chrome;
mod defaults;
mod guide;
mod preview;
mod questions;
mod shell;
mod view;

#[derive(Default)]
pub struct OrientationState {
    loaded: bool,
    busy: bool,
    error: Option<String>,
    request: u64,
    config: OnboardingConfig,
    baseline: String,
    published: String,
    revision: i64,
    step: usize,
    blocks: Option<HashMap<String, String>>,
    roles: Vec<crate::rest::guilds::GetGuildRolesResponseRolesItem>,
    authors: Vec<(String, String)>,
    inputs: HashMap<String, Entity<TextInput>>,
    asset_request: u64,
    preview: bool,
    preview_state: crate::member_journey::Journey,
    /// The accent colour picker popover: click position, hsv, the colour it opened with.
    accent_pick: Option<(gpui::Point<gpui::Pixels>, (f32, f32, f32), u32)>,
    /// The channel "Open" is working on.
    opening: Option<String>,
    /// Questions opened or closed by hand (an untitled one is open until closed).
    question_open: HashMap<String, bool>,
    /// The answer dialog.
    answer: Option<questions::AnswerDraft>,
    task_dialog: Option<guide::TaskDraft>,
    resource_dialog: Option<guide::ResourceDraft>,
    welcome_dialog: Option<guide::WelcomeDraft>,
}

fn serialized(config: &OnboardingConfig) -> String {
    serde_json::to_string(config).unwrap_or_default()
}

fn new_id() -> String {
    let mut bytes = rand::random::<[u8; 16]>();
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let text = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    format!(
        "{}-{}-{}-{}-{}",
        &text[..8],
        &text[8..12],
        &text[12..16],
        &text[16..20],
        &text[20..]
    )
}

/// Match React setupValidation, including allowing an incomplete configuration to be disabled.
fn setup_issues(
    config: &OnboardingConfig,
    blocks: Option<&HashMap<String, String>>,
    known: &[String],
) -> Vec<(usize, &'static str)> {
    if !config.enabled {
        return Vec::new();
    }
    let mut issues = Vec::new();
    let mut channels = config.default_channel_ids.clone();
    if config.mode == 1 {
        for prompt in config.prompts.iter().filter(|p| p.in_onboarding) {
            for option in &prompt.options {
                channels.extend(option.channel_ids.clone());
            }
        }
    }
    if channels.is_empty() || blocks.is_some_and(|b| !channels.iter().any(|id| !b.contains_key(id))) {
        issues.push((0, "orientation.requirements"));
    }
    if let Some(p) = config.prompts.iter().find(|p| {
        p.title.trim().is_empty() || p.options.is_empty() || p.options.iter().any(|o| o.title.trim().is_empty())
    }) {
        issues.push((if p.in_onboarding { 0 } else { 1 }, "orientation.incompleteQuestion"));
    }
    if config.guide.enabled {
        if config.guide.welcome.trim().is_empty() {
            issues.push((2, "orientation.welcomeRequired"));
        } else if config.guide.welcome_author_id.is_empty() {
            issues.push((2, "orientation.welcomeAuthorRequired"));
        }
        if config.guide.tasks.len() < 3
            || config
                .guide
                .tasks
                .iter()
                .any(|t| t.title.trim().is_empty() || t.channel_id.is_empty())
        {
            issues.push((2, "orientation.tasksHint"));
        }
        if blocks.is_some_and(|b| {
            config
                .guide
                .resource_channel_ids
                .iter()
                .any(|id| known.contains(id) && !b.contains_key(id))
        }) {
            issues.push((2, "orientation.resourceMustBeReadOnly"));
        }
    }
    issues
}

impl HomeView {
    pub(crate) fn bench_orientation_step(&mut self, step: usize) {
        self.server_settings.as_mut().unwrap().orientation.as_mut().unwrap().step = step;
    }

    pub(crate) fn bench_orientation_dialog(&mut self, scenario: &str, cx: &mut Context<Self>) {
        use crate::bench::settings::text;
        let state = self.server_settings.as_mut().unwrap().orientation.as_mut().unwrap();
        match scenario {
            "orientation-answer" => {
                let prompt = &state.config.prompts[0];
                let option = prompt.options[0].clone();
                state.answer = Some(questions::AnswerDraft {
                    question: prompt.id.clone(), existing: true,
                    title: text(&option.title, cx), description: text(&option.description, cx),
                    channel_query: text("", cx), role_query: text("", cx), emoji: text("", cx),
                    option,
                });
            }
            "orientation-task" => {
                let task = state.config.guide.tasks[0].clone();
                state.task_dialog = Some(guide::TaskDraft { title: text(&task.title, cx), existing: true, task });
            }
            "orientation-resource" => {
                let resource = state.config.guide.resources[0].clone();
                state.resource_dialog = Some(guide::ResourceDraft {
                    title: text(&resource.title, cx), description: text(&resource.description, cx),
                    previous: Some(resource.channel_id.clone()), resource,
                });
            }
            "orientation-welcome" => {
                state.welcome_dialog = Some(guide::WelcomeDraft {
                    author: state.config.guide.welcome_author_id.clone(),
                    text: text(&state.config.guide.welcome, cx),
                });
            }
            "orientation-accent" => {
                state.accent_pick = Some((gpui::point(px(520.), px(300.)), (0.25, 0.8, 0.8), 0x84cc16));
            }
            _ => unreachable!(),
        }
    }

    pub(super) fn ss_orientation_fixture(&mut self) {
        let config = OnboardingConfig {
            enabled: true,
            default_channel_ids: vec!["qa-chat".into()],
            prompts: vec![OnboardingPrompt {
                id: "qa-question".into(),
                title: "Hangi konular ilgini çekiyor?".into(),
                single_select: false,
                in_onboarding: true,
                options: vec![OnboardingOption {
                    id: "qa-option".into(),
                    title: "Tasarım ve ürün".into(),
                    description: "Yeni fikirleri birlikte geliştirelim.".into(),
                    channel_ids: vec!["qa-design".into()],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            guide: OnboardingConfigGuide {
                enabled: true,
                welcome: "Aramıza hoş geldin [@username]! Önce kendini tanıt, sonra birlikte üretmeye başlayalım."
                    .into(),
                welcome_author_id: "1".into(),
                tasks: [
                    ("Kendini tanıt", "qa-chat"),
                    ("Fikirlerini paylaş", "qa-design"),
                    ("Kuralları oku", "qa-rules"),
                ]
                .iter()
                .enumerate()
                .map(|(i, (title, channel))| OnboardingTask {
                    id: format!("qa-task-{i}"),
                    title: (*title).into(),
                    channel_id: (*channel).into(),
                    completion: Some(OnboardingTaskCompletion::Visit),
                    ..Default::default()
                })
                .collect(),
                resource_channel_ids: vec!["qa-rules".into()],
                resources: vec![OnboardingResource {
                    channel_id: "qa-rules".into(),
                    title: "Topluluk kuralları".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        if let Some(s) = self.server_settings.as_mut() {
            s.orientation = Some(OrientationState {
                loaded: true,
                baseline: serialized(&config),
                published: serialized(&config),
                config,
                blocks: Some(HashMap::from([("qa-rules".into(), "send".into())])),
                authors: vec![("1".into(), "Jubbio Ekibi".into())],
                ..Default::default()
            });
        }
    }
    pub(crate) fn ss_orientation_close_preview(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(o) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.orientation.as_mut())
            .filter(|o| o.preview)
        {
            o.preview = false;
            cx.notify();
            return true;
        }
        false
    }
    fn ss_orientation_allowed(&self) -> bool {
        self.server_settings.as_ref().is_some_and(|s| {
            let a = self.resolved_guild_access(&s.guild_id);
            a.has(crate::permissions::MANAGE_GUILD) && a.has(1 << 41)
        })
    }

    fn ss_orientation_load(&mut self, cx: &mut Context<Self>) {
        if !self.ss_orientation_allowed() {
            return;
        }
        let Some(s) = self.server_settings.as_mut() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        let o = s.orientation.get_or_insert_with(Default::default);
        if o.busy {
            return;
        }
        o.request += 1;
        let request = o.request;
        o.loaded = false;
        o.error = None;
        let target = guild.clone();
        self.run_in_background(
            move |client| {
                let draft = api::get_onboarding_draft(&client, &target)?;
                let roles = crate::rest::guilds::get_guild_roles(&client, &target)?;
                let mut authors: Vec<(String, String)> = Vec::new();
                for role in roles.roles.iter().filter(|r| {
                    r.permissions & (1 << 3) != 0 || (r.permissions & (1 << 5) != 0 && r.permissions & (1 << 41) != 0)
                }) {
                    if let Ok(page) =
                        crate::rest::guilds::get_members_by_role(&client, &target, &role.id, Some(1), Some(50))
                    {
                        for member in page.data {
                            let id = member.user_id.to_string();
                            if !authors.iter().any(|(known, _)| known == &id) {
                                let name = member.display_name.filter(|v| !v.is_empty()).unwrap_or(member.username);
                                authors.push((id, name));
                            }
                        }
                    }
                }
                Ok((draft, roles.roles, authors))
            },
            move |this, result, cx| {
                let Some(o) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.orientation.as_mut())
                    .filter(|o| o.request == request)
                else {
                    return;
                };
                o.loaded = true;
                match result {
                    Ok((draft, roles, authors)) => {
                        o.config = draft.config;
                        o.baseline = serialized(&o.config);
                        o.published = serialized(&draft.published);
                        o.revision = draft.revision;
                        o.blocks = draft.channel_blocks;
                        o.roles = roles;
                        o.authors = authors;
                        o.inputs.clear();
                    }
                    Err(error) => o.error = Some(error.message),
                }
                cx.notify();
            },
            cx,
        );
    }

    pub(crate) fn ss_orientation_dirty(&self) -> bool {
        self.server_settings
            .as_ref()
            .and_then(|s| s.orientation.as_ref())
            .is_some_and(|o| o.loaded && !o.baseline.is_empty() && serialized(&o.config) != o.baseline)
    }
    pub(crate) fn ss_orientation_saving(&self) -> bool {
        self.server_settings
            .as_ref()
            .and_then(|s| s.orientation.as_ref())
            .is_some_and(|o| o.busy)
    }
    pub(crate) fn ss_orientation_reset(&mut self, cx: &mut Context<Self>) {
        if let Some(o) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.orientation.as_mut())
            .filter(|o| !o.busy)
        {
            if let Ok(config) = serde_json::from_str(&o.baseline) {
                o.config = config;
                o.inputs.clear();
                o.error = None;
                cx.notify();
            }
        }
    }
    fn ss_orientation_change(&mut self, change: impl FnOnce(&mut OnboardingConfig), cx: &mut Context<Self>) {
        if !self.ss_orientation_allowed() {
            return;
        }
        if let Some(o) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.orientation.as_mut())
            .filter(|o| o.loaded && !o.busy)
        {
            change(&mut o.config);
            o.error = None;
            cx.notify();
        }
    }
    fn ss_orientation_channels(&self) -> Vec<(String, String, String)> {
        self.server_settings
            .as_ref()
            .and_then(|s| self.known_channels(&s.guild_id))
            .unwrap_or_default()
            .iter()
            .flat_map(|c| c.channels.iter())
            .map(|c| (c.id.clone(), c.name.clone(), c.channel_type.clone()))
            .collect()
    }
    pub(crate) fn ss_orientation_save(&mut self, publish: bool, cx: &mut Context<Self>) {
        if !self.ss_orientation_allowed() {
            return;
        }
        let known: Vec<_> = self.ss_orientation_channels().into_iter().map(|c| c.0).collect();
        let Some(s) = self.server_settings.as_mut() else { return };
        let (guild, instance) = (s.guild_id.clone(), s.instance);
        let Some(o) = s
            .orientation
            .as_mut()
            .filter(|o| o.loaded && !o.busy && !o.baseline.is_empty())
        else {
            return;
        };
        if publish {
            if let Some((step, key)) = setup_issues(&o.config, o.blocks.as_ref(), &known).first() {
                o.step = *step;
                o.error = Some(crate::i18n::tr(key).to_owned());
                cx.notify();
                return;
            }
        }
        let (config, revision) = (o.config.clone(), o.revision);
        let dirty = serialized(&config) != o.baseline;
        if !dirty && !publish {
            return;
        }
        o.busy = true;
        o.error = None;
        let target = guild.clone();
        // Retain a successful draft even if publishing fails. Its revision has already advanced.
        self.run_in_background(
            move |client| {
                if dirty {
                    api::save_onboarding_draft(&client, &target, &config, revision)?;
                }
                let next = revision + i64::from(dirty);
                let published = if publish {
                    Some(api::publish_onboarding(&client, &target, next))
                } else {
                    None
                };
                Ok((config, next, published))
            },
            move |this, result, cx| {
                let Some(o) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.orientation.as_mut())
                else {
                    return;
                };
                o.busy = false;
                let mut success = false;
                match result {
                    Ok((config, revision, publication)) => {
                        o.baseline = serialized(&config);
                        o.revision = revision;
                        match publication {
                            Some(Ok(_)) => {
                                o.published = o.baseline.clone();
                                success = true;
                            }
                            Some(Err(error)) => o.error = Some(error.message),
                            None => success = true,
                        }
                    }
                    Err(error) => o.error = Some(error.message),
                }
                if success {
                    this.toast(
                        crate::auth::ToastKind::Success,
                        crate::i18n::tr(if publish {
                            "orientation.published"
                        } else {
                            "orientation.saved"
                        }),
                        "",
                        cx,
                    );
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    fn ss_orientation_input(
        &mut self,
        key: String,
        text: &str,
        max: usize,
        multiline: bool,
        change: impl Fn(&mut OnboardingConfig, String) + 'static,
        cx: &mut Context<Self>,
    ) -> Entity<TextInput> {
        if let Some(input) = self
            .server_settings
            .as_ref()
            .and_then(|s| s.orientation.as_ref())
            .and_then(|o| o.inputs.get(&key))
        {
            return input.clone();
        }
        let input = cx.new(|cx| {
            let mut i = TextInput::new("", false, cx).with_max_len(max).with_max_bytes(max * 4);
            if multiline {
                i = i.with_multiline();
            }
            i.set_text(text, cx);
            i
        });
        let instance = self.server_settings.as_ref().unwrap().instance;
        let input_id = input.entity_id();
        let cache_key = key.clone();
        cx.subscribe(&input, move |this, input, _: &Edited, cx| {
            let current = this
                .server_settings
                .as_ref()
                .filter(|s| s.instance == instance)
                .and_then(|s| s.orientation.as_ref())
                .and_then(|o| o.inputs.get(&cache_key))
                .is_some_and(|i| i.entity_id() == input_id);
            if current {
                let text = input.read(cx).text().to_owned();
                this.ss_orientation_change(|c| change(c, text), cx);
            }
        })
        .detach();
        self.server_settings
            .as_mut()
            .unwrap()
            .orientation
            .as_mut()
            .unwrap()
            .inputs
            .insert(key, input.clone());
        input
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn server_orientation_allows_disabling_an_incomplete_guide() {
        let mut config = OnboardingConfig::default();
        config.guide.enabled = true;
        assert!(setup_issues(&config, Some(&HashMap::new()), &[]).is_empty());
        config.enabled = true;
        let issues = setup_issues(&config, Some(&HashMap::new()), &[]);
        assert!(issues.iter().any(|i| i.0 == 0));
        assert!(issues.iter().any(|i| i.1 == "orientation.tasksHint"));
    }
    #[test]
    fn server_orientation_advanced_mode_counts_prejoin_answer_channels() {
        let mut config = OnboardingConfig {
            enabled: true,
            mode: 1,
            ..Default::default()
        };
        config.prompts.push(OnboardingPrompt {
            title: "Choose".into(),
            in_onboarding: true,
            options: vec![OnboardingOption {
                title: "Chat".into(),
                channel_ids: vec!["chat".into()],
                ..Default::default()
            }],
            ..Default::default()
        });
        assert!(setup_issues(&config, Some(&HashMap::new()), &["chat".into()]).is_empty());
        config.mode = 0;
        assert_eq!(setup_issues(&config, Some(&HashMap::new()), &[])[0].0, 0);
    }
}
