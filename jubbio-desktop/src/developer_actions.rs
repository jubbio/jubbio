//! Desktop developer controls. All lists, decisions, and private inputs are bound to a
//! single settings tab and authenticated session. Only the transfer call receives the challenge.
use crate::{
    home::HomeView,
    i18n::{format as translate, tr},
    input::{Edited, TextInput},
    navigation::next_request_epoch,
    store_oauth::targets::Targets,
    theme::Theme,
    user_settings::Tab,
};
use chrono::{Local, Utc};
use gpui::{div, prelude::*, px, AnyElement, Context, Entity, SharedString};
use reqwest::Method;
use serde_json::Value;
mod bench;
mod model;
use model::*;
mod view;

pub(crate) struct Console {
    scope: Scope,
    request: u64,
    busy: bool,
    error: bool,
    write_failed: bool,
    transfer_changed: bool,
    saved: bool,
    index: Option<Index>,
    editor: Option<Editor>,
    confirm: Option<Change>,
    challenge: Option<Challenge>,
}
struct Editor {
    team: Team,
    member: Entity<TextInput>,
    rights: Rights,
    recipient: Entity<TextInput>,
    brief: Entity<TextInput>,
    targets: Option<TargetsEditor>,
    targets_failed: bool,
}
struct TargetsEditor {
    original: Targets,
    draft: Targets,
}
struct Challenge {
    factor: Factor,
    password: Entity<TextInput>,
    code: Entity<TextInput>,
    sent: bool,
    consent: bool,
}

fn entry(label: &'static str, max: usize, private: bool, cx: &mut Context<HomeView>) -> Entity<TextInput> {
    let editor = cx.new(|cx| {
        let placeholder = if label == "appTeam.brief" { "" } else { tr(label) };
        let input = TextInput::new(placeholder, private, cx).with_max_len(max);
        match label {
            "appTeam.brief" => input.with_multiline().with_box_height(96.0),
            _ => input,
        }
    });
    cx.subscribe(&editor, |_, _, _: &Edited, cx| cx.notify()).detach();
    editor
}
impl Challenge {
    fn proof<'a>(&'a self, cx: &'a Context<HomeView>) -> Proof<'a> {
        Proof {
            factor: self.factor,
            password: self.password.read(cx).text(),
            code: self.code.read(cx).text(),
        }
    }
}
impl Console {
    fn new(scope: Scope) -> Self {
        Self {
            scope,
            request: 0,
            busy: false,
            error: false,
            write_failed: false,
            transfer_changed: false,
            saved: false,
            index: None,
            editor: None,
            confirm: None,
            challenge: None,
        }
    }
    fn valid(&self, change: &Change) -> bool {
        let Some(list) = &self.index else {
            return false;
        };
        match (change, self.editor.as_ref()) {
            (Change::Reply { app, key, accept }, None) => {
                list.reply(*app, key, self.scope.actor, *accept, Utc::now()).is_some()
            }
            (_, Some(editor)) => {
                let current = match change {
                    Change::Targets(draft) => editor
                        .targets
                        .as_ref()
                        .is_some_and(|targets| targets.draft == *draft && targets.original != *draft),
                    _ => true,
                };
                current
                    && list.owner(editor.team.app).is_some()
                    && editor.team.permits(self.scope.actor, change, Utc::now())
            }
            _ => false,
        }
    }
    fn write(&self, change: &Change, cx: &Context<HomeView>) -> Option<Write> {
        if !self.valid(change) || !change.confirmed(self.confirm.as_ref()) {
            return None;
        }
        match change {
            Change::Reply { app, key, accept } => {
                self.index
                    .as_ref()?
                    .reply(*app, key, self.scope.actor, *accept, Utc::now())
            }
            _ => self.editor.as_ref()?.team.command(
                self.scope.actor,
                change,
                self.challenge.as_ref().filter(|p| p.consent).map(|p| p.proof(cx)),
                Utc::now(),
            ),
        }
    }
    fn handle(&mut self, click: Click, cx: &mut Context<HomeView>) -> Option<Job> {
        if self.busy {
            return None;
        }
        self.write_failed = false;
        match click {
            Click::Cancel => {
                self.confirm = None;
                self.challenge = None;
            }
            Click::Confirm(change) => {
                let send = self.write(&change, cx)?;
                self.challenge = None;
                self.confirm = None;
                return Some(Job::Send(change, send));
            }
            Click::Email
                if matches!(self.confirm, Some(Change::Offer(_)))
                    && self.challenge.as_ref().is_some_and(|p| p.factor == Factor::Email) =>
            {
                return Some(Job::Email)
            }
            Click::Consent(recipient, granted) if self.confirm == Some(Change::Offer(recipient)) => {
                let proof = self.challenge.as_mut()?;
                proof.consent = granted;
            }
            _ if self.confirm.is_some() => return None,
            Click::Index(n) => return Some(Job::Index(n)),
            Click::Open(app) => return Some(Job::Team(app, self.index.as_ref()?.team_path(app)?)),
            Click::LoadTargets => {
                let team = &self.editor.as_ref()?.team;
                return Some(Job::Targets(team.app, team.targets_path()?));
            }
            Click::Target(index) => {
                let editor = self.editor.as_mut()?;
                editor.team.targets_path()?;
                editor.targets.as_mut()?.draft.toggle(index);
                self.saved = false;
            }
            Click::ResetMember => {
                let editor = self.editor.as_mut()?;
                editor.member.update(cx, |input, cx| input.set_text("", cx));
                editor.rights = NONE;
            }
            Click::Preview(change) => {
                if !self.valid(&change) {
                    return None;
                }
                self.saved = false;
                if matches!(&change, Change::Verify(_) | Change::Targets(_)) {
                    let send = self
                        .editor
                        .as_ref()?
                        .team
                        .command(self.scope.actor, &change, None, Utc::now())?;
                    return Some(Job::Send(change, send));
                }
                if let Change::Offer(recipient) = change {
                    return Some(Job::Challenge(recipient));
                }
                self.confirm = Some(change);
            }
            Click::Edit(id) => {
                let e = self.editor.as_mut()?;
                if !e.team.editable {
                    return None;
                }
                let member = e.team.member(id)?;
                e.rights = member.rights;
                e.member.update(cx, |input, cx| input.set_text(&id.to_string(), cx));
            }
            Click::Right(i) => {
                let e = self.editor.as_mut()?;
                if !e.team.editable {
                    return None;
                }
                let right = e.rights.get_mut(i)?;
                *right = !*right;
                self.saved = false;
            }
            _ => return None,
        }
        None
    }

    fn apply(&mut self, reply: Reply, cx: &mut Context<HomeView>) -> Option<Job> {
        match reply {
            Reply::Index(list) => {
                self.index = Some(list);
                self.editor = None;
            }
            Reply::Team(team) => {
                // Saving a grant must not throw away an unsent verification
                // brief or an independent edit to the installation settings.
                if self.saved && self.editor.as_ref().is_some_and(|e| e.team.app == team.app) {
                    self.apply_refresh(Reply::Team(team), cx);
                    return None;
                }
                self.editor = Some(Editor {
                    team,
                    member: entry("appTeam.userId", 10, false, cx),
                    rights: NONE,
                    recipient: entry("appTeam.recipient", 10, false, cx),
                    brief: entry("appTeam.brief", BRIEF_MAX, false, cx),
                    targets: None,
                    targets_failed: false,
                });
            }
            Reply::Targets(app, targets) => {
                let e = self
                    .editor
                    .as_mut()
                    .filter(|e| e.team.app == app && e.team.targets_path().is_some())?;
                e.targets_failed = targets.is_none();
                e.targets = targets.map(|original| TargetsEditor {
                    original,
                    draft: original,
                });
            }
            Reply::Challenge(id, factor) => {
                self.confirm = Some(Change::Offer(id));
                self.challenge = Some(Challenge {
                    factor,
                    password: entry("appTeam.password", 512, true, cx),
                    code: entry("appTeam.otp", 64, true, cx),
                    sent: false,
                    consent: false,
                });
            }
            Reply::Sent => {
                if let Some(proof) = self.challenge.as_mut() {
                    proof.sent = true;
                }
            }
            Reply::Saved(change) => {
                self.saved = true;
                if let Change::Targets(targets) = change {
                    let e = self.editor.as_mut()?;
                    e.targets = Some(TargetsEditor {
                        original: targets,
                        draft: targets,
                    });
                    return None;
                }
                let Some(index) = self.index.as_ref() else {
                    self.fail();
                    return None;
                };
                if matches!(change, Change::Reply { .. }) {
                    return Some(Job::Index(1));
                }
                let Some(editor) = self.editor.as_ref() else {
                    self.fail();
                    return None;
                };
                if let Some(path) = index.team_path(editor.team.app) {
                    return Some(Job::Team(editor.team.app, path));
                } else {
                    self.fail();
                }
            }
        }
        None
    }
    fn apply_refresh(&mut self, reply: Reply, cx: &mut Context<HomeView>) -> bool {
        match reply {
            Reply::Index(list) if self.index.as_ref() != Some(&list) => {
                self.index = Some(list);
                if self.confirm.as_ref().is_some_and(|change| !self.valid(change)) {
                    self.confirm = None;
                }
            }
            Reply::Team(team) => {
                let Some(editor) = &mut self.editor else { return false };
                if editor.team.app != team.app || editor.team == team {
                    return false;
                }
                let selected = user(editor.member.read(cx).text().trim());
                if selected.is_some_and(|id| editor.team.member(id) != team.member(id)) || !team.editable {
                    editor.member = entry("appTeam.userId", 10, false, cx);
                    editor.rights = NONE;
                }
                if team.targets_path().is_none() {
                    editor.targets = None;
                    editor.targets_failed = false;
                }
                if editor.team.can_verify != team.can_verify
                    || editor.team.verification != team.verification
                    || !team.editable
                {
                    editor.brief = entry("appTeam.brief", BRIEF_MAX, false, cx);
                }
                if editor.team.outgoing != team.outgoing || editor.team.editable != team.editable {
                    editor.recipient = entry("appTeam.recipient", 10, false, cx);
                    self.challenge = None;
                    self.confirm = None;
                } else if let Some(Change::Rights(id, _)) = &self.confirm {
                    if editor.team.member(*id) != team.member(*id) {
                        self.confirm = None;
                    }
                }
                editor.team = team;
            }
            _ => return false,
        }
        true
    }
    fn fail(&mut self) {
        *self = Self {
            error: true,
            request: next_request_epoch(),
            ..Self::new(self.scope)
        };
    }
}

#[derive(Clone)]
enum Click {
    Index(u32),
    Open(i64),
    Edit(i64),
    Right(usize),
    Consent(i64, bool),
    ResetMember,
    LoadTargets,
    Target(usize),
    Preview(Change),
    Confirm(Change),
    Email,
    Cancel,
    Close,
}
enum Job {
    Index(u32),
    Team(i64, String),
    Targets(i64, String),
    Challenge(i64),
    Email,
    Send(Change, Write),
}
enum Reply {
    Index(Index),
    Team(Team),
    Targets(i64, Option<Targets>),
    Challenge(i64, Factor),
    Sent,
    Saved(Change),
}

impl Job {
    fn fetch(self, api: crate::app_api::AppApi) -> Result<Option<Reply>, crate::api::ApiError> {
        let get = |path: &str| api.silent_json::<Value>(Method::GET, path, None);
        Ok(match self {
            Self::Index(page) => {
                let Some(path) = list_path(page) else { return Ok(None) };
                let data = get(&path)?;
                Index::read(page, &data, &get(INCOMING)?).map(Reply::Index)
            }
            Self::Team(app, path) => Team::read(app, &get(&path)?).map(Reply::Team),
            Self::Targets(app, path) => Some(Reply::Targets(
                app,
                get(&path).ok().and_then(|v| Targets::read(app, &v)),
            )),
            Self::Challenge(id) => Factor::read(&get(FACTOR)?).map(|factor| Reply::Challenge(id, factor)),
            Self::Email => {
                let reply = api.silent_json::<Value>(Method::POST, EMAIL, None)?;
                reply["message"].is_string().then_some(Reply::Sent)
            }
            Self::Send(change, send) => {
                let value = api.silent_json::<Value>(
                    if send.put { Method::PUT } else { Method::POST },
                    &send.path,
                    send.body.as_ref(),
                )?;
                let valid = change.succeeded(&value);
                valid.then_some(Reply::Saved(change))
            }
        })
    }
}

impl HomeView {
    fn developer_scope(&self) -> Option<Scope> {
        if self.settings.as_ref()?.active != Tab::Developer || !self.tools_online() {
            return None;
        }
        let actor = self.data()?.me.id;
        (actor > 0).then_some(Scope {
            actor,
            generation: self.realtime.generation,
        })
    }
    fn developer_click(&mut self, expected: Option<(Scope, u64)>, click: Click, cx: &mut Context<Self>) {
        let Some(scope) = self.developer_scope() else {
            return;
        };
        let Some(state) = self.settings.as_mut() else {
            return;
        };
        if expected.is_none() {
            if state.developer_actions.is_some() || !matches!(click, Click::Index(1)) {
                return;
            }
            state.developer_actions = Some(Box::new(Console::new(scope)));
        }
        let Some(ui) = state.developer_actions.as_mut() else {
            return;
        };
        if ui.scope != scope
            || expected.is_some_and(|(owner, request)| !owner.current(Some(scope), request, ui.request))
        {
            return;
        }
        if matches!(click, Click::Close) {
            state.developer_actions = None;
            cx.notify();
            return;
        }
        ui.transfer_changed = false;
        if let Some(job) = ui.handle(click, cx) {
            ui.saved = false;
            self.developer_load(job, cx);
        }
        cx.notify();
    }
    // Revalidate only the open view. A user-initiated request, closing settings
    // or switching accounts invalidates both the timer and its in-flight result.
    fn developer_schedule_refresh(&self, cx: &mut Context<Self>) {
        let Some(ui) = self.settings.as_ref().and_then(|s| s.developer_actions.as_ref()) else {
            return;
        };
        if ui.busy || ui.error || ui.index.is_none() {
            return;
        }
        let (scope, request) = (ui.scope, ui.request);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_secs(3)).await;
            let _ = this.update(cx, |this, cx| this.developer_refresh(scope, request, cx));
        })
        .detach();
    }

    fn developer_refresh(&mut self, scope: Scope, request: u64, cx: &mut Context<Self>) {
        let Some(ui) = self.settings.as_ref().and_then(|s| s.developer_actions.as_ref()) else {
            return;
        };
        if ui.scope != scope || !scope.current(self.developer_scope(), request, ui.request) || ui.busy {
            return;
        }
        let Some(list) = &ui.index else { return };
        let job = if let Some(editor) = &ui.editor {
            let app = editor.team.app;
            let Some(path) = list.team_path(app) else { return };
            Job::Team(app, path)
        } else {
            Job::Index(list.page)
        };
        self.run_in_background(
            move |api| job.fetch(api),
            move |this, result, cx| {
                let active = this.developer_scope();
                let Some(ui) = this.settings.as_mut().and_then(|s| s.developer_actions.as_mut()) else {
                    return;
                };
                if ui.scope != scope || !scope.current(active, request, ui.request) || ui.busy {
                    return;
                }
                match result {
                    Err(error) if ui.editor.is_some() && matches!(error.status, Some(403 | 404)) => {
                        **ui = Console::new(scope);
                        this.developer_load(Job::Index(1), cx);
                        cx.notify();
                        return;
                    }
                    Ok(Some(reply)) => {
                        if ui.apply_refresh(reply, cx) {
                            ui.request = next_request_epoch();
                            ui.saved = false;
                            cx.notify();
                        }
                    }
                    _ => {}
                }
                this.developer_schedule_refresh(cx);
            },
            cx,
        );
    }
    fn developer_load(&mut self, job: Job, cx: &mut Context<Self>) {
        let Some(ui) = self.settings.as_mut().and_then(|s| s.developer_actions.as_mut()) else {
            return;
        };
        ui.busy = true;
        ui.error = false;
        let scope = ui.scope;
        let request = next_request_epoch();
        ui.request = request;
        let transfer = matches!(&job, Job::Send(Change::Offer(_) | Change::Cancel(_), _));
        let edit = matches!(
            &job,
            Job::Send(Change::Verify(_) | Change::Targets(_) | Change::Rights(_, _), _)
        );
        self.run_in_background(
            move |api| job.fetch(api),
            move |this, result, cx| {
                let active = this.developer_scope();
                let Some(ui) = this.settings.as_mut().and_then(|s| s.developer_actions.as_mut()) else {
                    return;
                };
                if !scope.current(active, request, ui.request) || scope != ui.scope {
                    return;
                }
                ui.busy = false;
                match result {
                    Err(error) if transfer && error.status == Some(409) => {
                        // A different offer is active. Drop the proof and refresh without replaying the transfer.
                        let refresh = ui.editor.as_ref().and_then(|editor| {
                            let app = editor.team.app;
                            Some(Job::Team(app, ui.index.as_ref()?.team_path(app)?))
                        });
                        if let Some(refresh) = refresh {
                            ui.transfer_changed = true;
                            ui.confirm = None;
                            ui.challenge = None;
                            ui.editor = None;
                            this.developer_load(refresh, cx);
                        } else {
                            ui.fail();
                        }
                    }
                    Ok(Some(reply)) => {
                        if matches!(&reply, Reply::Saved(Change::Targets(_))) {
                            this.stores.profiles.invalidate_bot_installs();
                        }
                        if let Some(next) = ui.apply(reply, cx) {
                            this.developer_load(next, cx);
                        }
                    }
                    _ if edit => ui.write_failed = true,
                    _ => ui.fail(),
                }
                this.developer_schedule_refresh(cx);
                cx.notify();
            },
            cx,
        );
    }
}
