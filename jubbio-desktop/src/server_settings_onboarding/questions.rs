use super::*;

pub struct QuestionEditor {
    pub(super) id: Option<String>,
    pub(super) question: Entity<TextInput>,
    pub(super) placeholder: Entity<TextInput>,
    pub(super) required: bool,
}

impl HomeView {
    pub(super) fn ss_question_edit(&mut self, question: Option<ApplicationQuestion>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        if !self
            .resolved_guild_access(&state.guild_id)
            .has(crate::permissions::MANAGE_GUILD)
        {
            return;
        }
        let Some(os) = state.onboarding.as_ref().filter(|o| !o.question_busy) else {
            return;
        };
        if question.is_none() && os.questions.as_ref().is_some_and(|q| q.len() >= 5) {
            return;
        }
        let text = question
            .as_ref()
            .map(|q| q.question.as_str())
            .unwrap_or_default()
            .to_owned();
        let hint = question
            .as_ref()
            .and_then(|q| q.placeholder.as_deref())
            .unwrap_or_default()
            .to_owned();
        let input = cx.new(|cx| {
            let mut input = TextInput::new(
                crate::i18n::tr("serverSettings.onboarding.questionPlaceholder"),
                false,
                cx,
            )
            .with_max_len(500)
            .with_max_bytes(2000);
            input.set_text(&text, cx);
            input
        });
        let placeholder = cx.new(|cx| {
            let mut input = TextInput::new(crate::i18n::tr("serverSettings.onboarding.placeholderHint"), false, cx)
                .with_max_len(200)
                .with_max_bytes(800);
            input.set_text(&hint, cx);
            input
        });
        for entity in [&input, &placeholder] {
            cx.subscribe(entity, |_, _, _: &Edited, cx| cx.notify()).detach();
        }
        if question.is_none() {
            cx.subscribe(&input, |this, _, _: &crate::input::Submit, cx| this.ss_question_commit(cx)).detach();
        }
        input.read(cx).focus(window);
        self.server_settings
            .as_mut()
            .unwrap()
            .onboarding
            .as_mut()
            .unwrap()
            .question_editor = Some(QuestionEditor {
            id: question.as_ref().map(|q| q.id.clone()),
            question: input,
            placeholder,
            required: question.as_ref().is_none_or(|q| q.required),
        });
        cx.notify();
    }

    pub(super) fn ss_question_commit(&mut self, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(crate::permissions::MANAGE_GUILD) {
            return;
        }
        let Some(os) = state.onboarding.as_ref().filter(|o| !o.question_busy) else {
            return;
        };
        let Some(editor) = &os.question_editor else { return };
        let text = editor.question.read(cx).text().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let hint = editor.placeholder.read(cx).text().trim().to_owned();
        let required = editor.required;
        let id = editor.id.clone();
        let input = editor.question.entity_id();
        if id.is_none() && os.questions.as_ref().is_some_and(|q| q.len() >= 5) {
            return;
        }
        self.server_settings
            .as_mut()
            .unwrap()
            .onboarding
            .as_mut()
            .unwrap()
            .question_busy = true;
        let target = guild.clone();
        self.run_in_background(
            move |api| match id {
                Some(id) => crate::rest::guilds::update_application_question(
                    &api,
                    &target,
                    &id,
                    &crate::rest::guilds::UpdateApplicationQuestionData {
                        question: Some(text),
                        required: Some(required),
                        placeholder: (!hint.is_empty()).then_some(hint),
                        ..Default::default()
                    },
                ),
                None => crate::rest::guilds::create_application_question(
                    &api,
                    &target,
                    &text,
                    Some(required),
                    (!hint.is_empty()).then_some(hint.as_str()),
                ),
            },
            move |this, result, cx| {
                let Some(os) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.onboarding.as_mut())
                else {
                    return;
                };
                os.question_busy = false;
                match result {
                    Ok(question) => {
                        let rows = os.questions.get_or_insert_with(Vec::new);
                        if let Some(row) = rows.iter_mut().find(|q| q.id == question.id) {
                            *row = question;
                        } else {
                            rows.push(question);
                        }
                        if os
                            .question_editor
                            .as_ref()
                            .is_some_and(|e| e.question.entity_id() == input)
                        {
                            os.question_editor = None;
                        }
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }

    pub(super) fn ss_question_delete(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(state) = self.server_settings.as_ref() else {
            return;
        };
        let (guild, instance) = (state.guild_id.clone(), state.instance);
        if !self.resolved_guild_access(&guild).has(crate::permissions::MANAGE_GUILD) {
            return;
        }
        let Some(os) = self
            .server_settings
            .as_mut()
            .and_then(|s| s.onboarding.as_mut())
            .filter(|o| !o.question_busy)
        else {
            return;
        };
        os.question_busy = true;
        os.deleting_question = Some(id.clone());
        let target = guild.clone();
        let qid = id.clone();
        self.run_in_background(
            move |api| crate::rest::guilds::delete_application_question(&api, &target, &qid),
            move |this, result, cx| {
                let Some(os) = this
                    .server_settings
                    .as_mut()
                    .filter(|s| s.guild_id == guild && s.instance == instance)
                    .and_then(|s| s.onboarding.as_mut())
                else {
                    return;
                };
                os.question_busy = false;
                os.deleting_question = None;
                match result {
                    Ok(()) => {
                        if let Some(rows) = os.questions.as_mut() {
                            rows.retain(|q| q.id != id);
                        }
                        if os.question_editor.as_ref().is_some_and(|e| e.id.as_ref() == Some(&id)) {
                            os.question_editor = None;
                        }
                    }
                    Err(error) => this.toast(crate::auth::ToastKind::Error, &error.message, "", cx),
                }
                cx.notify();
            },
            cx,
        );
        cx.notify();
    }
}
