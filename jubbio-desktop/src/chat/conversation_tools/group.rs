use super::*;
use model::Rights;

impl HomeView {
    fn current_group(&self) -> Option<&Scope> {
        self.message_ui
            .conversation
            .current
            .as_ref()
            .filter(|s| s.peer.is_none() && self.still_current(s))
    }
    pub(crate) fn can_manage_group_editor(&self) -> bool {
        self.current_group().is_some_and(|scope| {
            self.edit_group
                .as_ref()
                .is_some_and(|editor| editor.channel == scope.channel && editor.access.owner(scope.me))
        })
    }
    pub(crate) fn can_remove_group_member(&self, id: i64) -> bool {
        self.current_group().is_some_and(|s| {
            self.edit_group
                .as_ref()
                .is_some_and(|editor| editor.channel == s.channel && editor.access.removable(s.me, id))
        })
    }
    pub(crate) fn known_group_bot(&self, id: i64) -> bool {
        self.data().is_some_and(|data| {
            data.dms
                .iter()
                .flat_map(|dm| dm.participant.iter().chain(&dm.participants))
                .any(|person| person.user_id == id && bot(person))
        }) || self
            .edit_group
            .as_ref()
            .and_then(|editor| editor.access.rights.as_ref())
            .is_some_and(|r| r.bots.iter().any(|choice| choice.id == id))
    }
    pub(crate) fn invalidate_group_rights(&mut self, channel: &str, cx: &mut Context<Self>) {
        let Some(editor) = self.edit_group.as_mut().filter(|editor| editor.channel == channel) else {
            return;
        };
        editor.access = Access::default();
        self.refresh_group_rights(cx);
        cx.notify();
    }
    pub(crate) fn refresh_group_rights(&mut self, cx: &mut Context<Self>) {
        let Some(scope) = self.current_group().cloned() else {
            return;
        };
        let Some(editor) = self
            .edit_group
            .as_mut()
            .filter(|editor| editor.channel == scope.channel)
        else {
            return;
        };
        let access = &mut editor.access;
        if access.request.is_some() {
            return;
        }
        let request = crate::navigation::next_request_epoch();
        access.request = Some(request);
        let path = format!("/api/v1/dm/{}/group/access", scope.channel);
        self.run_in_background(
            move |api| api.silent_json::<Rights>(reqwest::Method::GET, &path, None),
            move |view, result, cx| {
                if !view.shows_current(&scope) {
                    return;
                }
                let Some(editor) = view
                    .edit_group
                    .as_mut()
                    .filter(|editor| editor.channel == scope.channel)
                else {
                    return;
                };
                let failed = result.is_err();
                let previous = editor.access.owner(scope.me);
                if !editor.access.receive(request, result.ok()) {
                    return;
                }
                if (previous || !failed) && !editor.access.owner(scope.me) {
                    // Discard unsaved edits when ownership changes.
                    view.close_edit_group(cx);
                }
                cx.notify();
            },
            cx,
        );
    }
}
